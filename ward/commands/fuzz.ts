// `pnpm ward fuzz`：長いルールの fuzz を release で回し、結果を `out/fuzz/<時刻>/` に残す。
//
// 既定はランダムと貪欲法の10万局と、測定で15分に収まるMCTSの局数。
// `crates/probe` の `--example fuzz` をビルドし、既定の方策と `--mcts` の2回回す。
// `--seed` が無ければ、時刻から作った seed で始める（`timeSeed`）。
//
// 子の標準出力と標準エラーは、ログと画面の両方へ行の単位で流す。
// `--example fuzz` は30秒ごとの経過と、落ちた局の行を標準エラーに出し、最後に `totals:` の行を標準出力に出す。
// 止められても、それまでの経過と落ちた局の行はログに残る。
//
// `summary.txt` は始めに `result: running` と `pid` を書いて作る。
// 回（build・default・mcts）が終わるごとに、その回の行と `--example fuzz` の `totals:` の行を足して書き直す。
// 全部が終わると `result: passed` か `result: failed`、経った時間、落ちた回と落ちた seed（先頭20件）を書く。
// 途中で止められると `result: running` のまま残るので、`pid` のプロセスが生きているかで止まったかを読む。
// 書き直しは一時ファイルから置き換えるので、途中で切れた `summary.txt` は残らない。
//
// 終了コードは、2回とも終了コード0なら0、どちらかが失敗すれば1、引数が誤っていれば2。出力の形では判定しない。
// 失敗したときは、落ちた seed を1局だけ再実行するコマンドを出す。
import { mkdir, open, readFile, rename, writeFile } from "node:fs/promises";
import { availableParallelism } from "node:os";
import { join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { parseArgs } from "node:util";

import { exists } from "../lib/fs.ts";
import { describeError } from "../lib/json.ts";
import { lowerPriority } from "../lib/priority.ts";
import { type OutputLine, runProcess, streamProcess } from "../lib/process.ts";
import { fileStamp, nowUtc } from "../lib/time.ts";

/** 既定の局数（ランダムと貪欲法）。 */
const DEFAULT_GAMES = 100_000n;
/** 既定の局数（MCTS）。測定で15分に収まる数。 */
const DEFAULT_MCTS_GAMES = 4_000n;
/** u64 の最大値。 */
const U64_MAX = (1n << 64n) - 1n;

/** 引数の説明。`--help` で出す。 */
const USAGE = [
  "usage: pnpm ward fuzz [options]",
  "",
  "  --games <N>        games with the random and greedy policies (default: 100000)",
  "  --mcts-games <N>   games with MCTS (default: 4000)",
  "  --seed <N>         first seed (default: made from the clock)",
  "  -j <N>             run N worker threads (default: the available parallelism)",
  "  --help             show this help",
].join("\n");

/** コマンドの引数。 */
export interface FuzzOptions {
  readonly games: bigint;
  readonly mctsGames: bigint;
  /** 指定が無ければ時刻から作る。 */
  readonly seed: bigint | undefined;
  readonly jobs: number;
}

/** 引数を読んだ結果。 */
export type ParsedArguments =
  | { readonly kind: "ok"; readonly options: FuzzOptions }
  | { readonly kind: "help"; readonly message: string }
  | { readonly kind: "error"; readonly message: string };

/** 引数を読む。誤りは文にして返す（呼び手は2で終わる）。 */
export function parseArguments(args: readonly string[]): ParsedArguments {
  if (args.includes("--help") || args.includes("-h")) {
    return { kind: "help", message: USAGE };
  }
  let values;
  try {
    values = parseArgs({
      args,
      options: {
        games: { type: "string" },
        "mcts-games": { type: "string" },
        seed: { type: "string" },
        j: { type: "string", short: "j" },
      },
      allowPositionals: false,
      strict: true,
    });
  } catch (error) {
    return {
      kind: "error",
      message: `${describeError(error)}\nusage: pnpm ward fuzz [options]`,
    };
  }
  const gamesText = values.values.games;
  let games = DEFAULT_GAMES;
  if (gamesText !== undefined) {
    const parsed = parseUnsigned(gamesText, 1n);
    if (parsed === undefined) {
      return {
        kind: "error",
        message: `--games: a number of at least 1 is expected: ${gamesText}\nusage: pnpm ward fuzz [options]`,
      };
    }
    games = parsed;
  }
  const mctsText = values.values["mcts-games"];
  let mctsGames = DEFAULT_MCTS_GAMES;
  if (mctsText !== undefined) {
    const parsed = parseUnsigned(mctsText, 1n);
    if (parsed === undefined) {
      return {
        kind: "error",
        message: `--mcts-games: a number of at least 1 is expected: ${mctsText}\nusage: pnpm ward fuzz [options]`,
      };
    }
    mctsGames = parsed;
  }
  const seedText = values.values.seed;
  let seed: bigint | undefined;
  if (seedText !== undefined) {
    seed = parseUnsigned(seedText, 0n);
    if (seed === undefined) {
      return {
        kind: "error",
        message: `--seed: a number up to ${U64_MAX.toString()} is expected: ${seedText}\nusage: pnpm ward fuzz [options]`,
      };
    }
  }
  let jobs = availableParallelism();
  const jobsText = values.values.j;
  if (jobsText !== undefined) {
    const parsed = Number(jobsText);
    if (!/^[1-9][0-9]*$/u.test(jobsText) || !Number.isSafeInteger(parsed)) {
      return {
        kind: "error",
        message: `-j: a positive number is expected: ${jobsText}\nusage: pnpm ward fuzz [options]`,
      };
    }
    jobs = parsed;
  }
  return { kind: "ok", options: { games, mctsGames, seed, jobs } };
}

/** 10進の数を読む。数でないか、`minimum` 未満か、u64 を超えるなら `undefined`。 */
function parseUnsigned(text: string, minimum: bigint): bigint | undefined {
  if (!/^[0-9]+$/u.test(text)) {
    return undefined;
  }
  const value = BigInt(text);
  return value >= minimum && value <= U64_MAX ? value : undefined;
}

/** `games` 局の最後の seed。あふれるか0局なら `undefined`。 */
export function checkedLastSeed(seed: bigint, games: bigint): bigint | undefined {
  if (games < 1n) {
    return undefined;
  }
  const last = seed + games - 1n;
  return last <= U64_MAX ? last : undefined;
}

/** 最後の局の seed から作る `Agent` の seed（`setup.seed * 2 + 1`）があふれないこと。 */
export function seedRangeFits(seed: bigint, games: bigint): boolean {
  const last = checkedLastSeed(seed, games);
  return last !== undefined && last * 2n + 1n <= U64_MAX;
}

/** その局数で使える最大の seed。どの seed でもあふれるなら `undefined`。 */
export function maxSeed(games: bigint): bigint | undefined {
  const max = (U64_MAX - 1n) / 2n - (games > 0n ? games - 1n : 0n);
  return max >= 0n ? max : undefined;
}

/** 時刻から作る seed。Unix 時刻のミリ秒を1000倍し、単調時計のマイクロ秒の下3桁を足す。
 * 同じ秒に始めても別の局になる。 */
function timeSeed(): bigint {
  return BigInt(Date.now()) * 1000n + ((process.hrtime.bigint() / 1000n) % 1000n);
}

/** fuzz を回して終了コードを返す。 */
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
  const seed = options.seed ?? timeSeed();
  const most = options.games > options.mctsGames ? options.games : options.mctsGames;
  if (!seedRangeFits(seed, most)) {
    const max = maxSeed(most);
    if (max === undefined) {
      console.error(`${most.toString()} games overflow the agents' seeds with any seed`);
    } else {
      console.error(
        `seed ${seed.toString()} with ${most.toString()} games overflows the agents' seeds: use a seed at most ${max.toString()}`,
      );
    }
    return 2;
  }
  try {
    return await runFuzz(root, options, seed);
  } catch (error) {
    console.error(describeError(error));
    return 1;
  }
}

/** 1回の fuzz。 */
interface Run {
  readonly name: string;
  readonly games: bigint;
  /** `--mcts` を付けた回か。再実行のコマンドに使う。 */
  readonly mcts: boolean;
  readonly command: readonly string[];
}

/** 失敗した回と、ログから読んだ落ちた seed。 */
export interface FailedRun {
  readonly name: string;
  readonly seeds: readonly bigint[];
}

/** 要約に書く、回ごとの値。build は局数を持たない。 */
export interface Step {
  readonly name: string;
  readonly games: bigint | undefined;
  readonly code: number;
  readonly log: string;
}

/** `summary.txt` の行。書き直すたびに全体を作り直す。 */
export class Summary {
  private readonly body: string[];
  private result: string;

  private constructor(body: string[], result: string) {
    this.body = body;
    this.result = result;
  }

  /** 始めた時点の見出し。止まったかを読む側が使うプロセスIDと `result: running` を持つ。 */
  static start(
    commit: string,
    dirty: boolean,
    seed: bigint,
    started: string,
    pid: number,
    commands: readonly (readonly string[])[],
  ): Summary {
    const body = [
      `commit ${commit}`,
      `working tree dirty: ${dirty ? "yes" : "no"}`,
      `seed ${seed.toString()}`,
      `started ${started}`,
    ];
    for (const command of commands) {
      body.push(`command: ${command.join(" ")}`);
    }
    body.push(`pid ${pid.toString()}`);
    return new Summary(body, "result: running");
  }

  /** 回が終わるごとに、その回の行と、あれば `totals:` の行を足す。 */
  pushStep(step: Step, totals: string | undefined): void {
    const games = step.games === undefined ? "" : `${step.games.toString()} games, `;
    this.body.push(`${step.name}: ${games}exit code ${step.code.toString()}, output ${step.log}`);
    if (totals !== undefined) {
      this.body.push(totals);
    }
  }

  /** 全部が終わったときの行。落ちた回と、ログから読んだ落ちた seed（先頭20件）を足す。 */
  finish(seconds: number, failed: readonly FailedRun[]): void {
    this.body.push(`elapsed ${seconds.toFixed(1)} s`);
    if (failed.length === 0) {
      this.result = "result: passed";
      return;
    }
    this.result = "result: failed";
    for (const failedRun of failed) {
      this.body.push(`failed: ${failedRun.name}`);
    }
    for (const seed of failed.flatMap((failedRun) => failedRun.seeds).slice(0, 20)) {
      this.body.push(`failed seed ${seed.toString()}`);
    }
  }

  /** 見出しと回の行の後ろに、`result:` の行を置いた全体。 */
  lines(): readonly string[] {
    return [...this.body, this.result];
  }
}

/** 1回の fuzz のコマンド。`jobs` を省くと `--jobs` を渡さない（1局の再実行）。 */
export function fuzzCommand(
  games: bigint,
  seed: bigint,
  mcts: boolean,
  jobs: number | undefined,
): readonly string[] {
  const command = [
    "cargo",
    "run",
    "--quiet",
    "--release",
    "-p",
    "cardsim-probe",
    "--example",
    "fuzz",
    "--",
    games.toString(),
    "--seed",
    seed.toString(),
  ];
  if (jobs !== undefined) {
    command.push("--jobs", jobs.toString());
  }
  if (mcts) {
    command.push("--mcts");
  }
  return command;
}

/** 再実行の案内。作業ツリーが汚れていれば、落ちたコードはコミットに無いので切り替えない。 */
export function rerunLines(
  seeds: readonly bigint[],
  mcts: boolean,
  commit: string,
  dirty: boolean,
): readonly string[] {
  const lines = dirty
    ? [
        `fuzz: failed on uncommitted changes on top of ${commit}`,
        "fuzz: rerun one failed game in this working tree, unchanged, with:",
      ]
    : [
        `fuzz: failed at commit ${commit}`,
        "fuzz: rerun one failed game with:",
        `  git switch --detach ${commit}`,
      ];
  for (const seed of seeds.slice(0, 20)) {
    lines.push(`  ${fuzzCommand(1n, seed, mcts, undefined).join(" ")}`);
  }
  return lines;
}

/** ログから `seed <N> step ...` のNを重複せずに読む。合否には使わず、再実行の案内だけに使う。 */
export function failedSeeds(text: string): readonly bigint[] {
  const seeds: bigint[] = [];
  for (const line of text.split("\n")) {
    const rest = line.split("seed ").at(1);
    if (rest === undefined) {
      continue;
    }
    const match = /^[0-9]+/u.exec(rest);
    if (match === null) {
      continue;
    }
    const seed = BigInt(match[0]);
    if (seed > U64_MAX || seeds.includes(seed)) {
      continue;
    }
    seeds.push(seed);
  }
  return seeds;
}

/** ログの最後の `totals:` の行。無ければ `undefined`。合否には使わず、要約に写すだけ。 */
export function totalsOf(text: string): string | undefined {
  const lines = text.split("\n");
  for (let index = lines.length - 1; index >= 0; index -= 1) {
    const line = lines[index] ?? "";
    if (line.startsWith("totals:")) {
      return line.trimEnd();
    }
  }
  return undefined;
}

/** fuzz の段取り。 */
async function runFuzz(root: string, options: FuzzOptions, seed: bigint): Promise<number> {
  const dir = await runDirectory(root);
  // `-j` はビルドにも渡す。`-j 2` でビルドだけが全部のプロセッサを使わないように。
  const build = [
    "cargo",
    "build",
    "--release",
    "-j",
    options.jobs.toString(),
    "-p",
    "cardsim-probe",
    "--example",
    "fuzz",
  ];
  const defaultRun: Run = {
    name: "default",
    games: options.games,
    mcts: false,
    command: fuzzCommand(options.games, seed, false, options.jobs),
  };
  const mctsRun: Run = {
    name: "mcts",
    games: options.mctsGames,
    mcts: true,
    command: fuzzCommand(options.mctsGames, seed, true, options.jobs),
  };
  const runs: readonly [Run, Run] = [defaultRun, mctsRun];
  const commit = (await gitFirstLine(root, ["rev-parse", "HEAD"])) ?? "unknown";
  const dirty = await gitDirty(root);
  const started = performance.now();
  const commands = [build, defaultRun.command, mctsRun.command];
  const summary = Summary.start(commit, dirty, seed, nowUtc(), process.pid, commands);
  await writeSummary(dir, summary.lines());

  console.log(`fuzz: commit ${commit}, seed ${seed.toString()}`);
  console.log(`fuzz: output ${dir}`);
  const buildLog = join(dir, "build.log");
  console.log(`fuzz: ${build.join(" ")}`);
  let code = await execute(root, build, buildLog);
  summary.pushStep({ name: "build", games: undefined, code, log: buildLog }, undefined);
  await keepSummary(dir, summary.lines());
  if (code !== 0) {
    summary.finish((performance.now() - started) / 1000, [{ name: "build", seeds: [] }]);
    await keepSummary(dir, summary.lines());
    console.log(`fuzz: the build failed; the output is in ${buildLog}`);
    return 1;
  }

  const failed: Run[] = [];
  for (const round of runs) {
    const log = join(dir, `${round.name}.log`);
    console.log(`fuzz: ${round.command.join(" ")}`);
    code = await execute(root, round.command, log);
    const totals = totalsOf(await readLogText(log));
    summary.pushStep({ name: round.name, games: round.games, code, log }, totals);
    await keepSummary(dir, summary.lines());
    if (code !== 0) {
      failed.push(round);
    }
  }
  const seconds = (performance.now() - started) / 1000;
  const failedSeedsByRun: FailedRun[] = [];
  for (const round of failed) {
    const log = join(dir, `${round.name}.log`);
    failedSeedsByRun.push({ name: round.name, seeds: failedSeeds(await readLogText(log)) });
  }
  summary.finish(seconds, failedSeedsByRun);
  await keepSummary(dir, summary.lines());
  console.log(
    `fuzz: ${failed.length === 0 ? "passed" : "FAILED"} in ${seconds.toFixed(1)} s; output ${dir}`,
  );
  if (failed.length === 0) {
    return 0;
  }
  for (const round of failed) {
    await printReruns(dir, round, seed, commit, dirty);
  }
  return 1;
}

/** この実行の出力を置くディレクトリ。同じ秒に2回走ったら後ろに番号を付ける。 */
async function runDirectory(root: string): Promise<string> {
  const base = join(root, "out", "fuzz");
  const stamp = fileStamp();
  let dir = join(base, stamp);
  let suffix = 1;
  while (await exists(dir)) {
    suffix += 1;
    dir = join(base, `${stamp}-${suffix}`);
  }
  try {
    await mkdir(dir, { recursive: true });
  } catch (error) {
    throw new Error(`cannot make ${dir}: ${describeError(error)}`, { cause: error });
  }
  return dir;
}

/** 失敗した回の、1局だけの再実行コマンドを出す。落ちた seed はログから読む。 */
async function printReruns(
  dir: string,
  round: Run,
  start: bigint,
  commit: string,
  dirty: boolean,
): Promise<void> {
  const log = join(dir, `${round.name}.log`);
  const seeds = failedSeeds(await readLogText(log));
  console.log();
  console.log(`fuzz: ${round.name} failed; the output is in ${log}`);
  if (seeds.length === 0) {
    console.log(
      `fuzz: no failed seed was reported; rerun the range with --seed ${start.toString()}`,
    );
    return;
  }
  for (const line of rerunLines(seeds, round.mcts, commit, dirty)) {
    console.log(line);
  }
}

/** 回っている間の要約の書き直し。
 * 読む側が開いていて置き換えが断られても、長い fuzz を止めずに少し待って数回やり直し、それでも駄目なら警告して続ける（次の書き直しでまた試す）。 */
export async function keepSummary(dir: string, lines: readonly string[]): Promise<void> {
  const attempts = 5;
  for (let attempt = 1; attempt <= attempts; attempt += 1) {
    try {
      await writeSummary(dir, lines);
      return;
    } catch (error) {
      if (attempt === attempts) {
        console.error(`fuzz: warning: ${describeError(error)}; the run goes on`);
        return;
      }
      await sleep(200);
    }
  }
}

/** 要約を一時ファイルに書いてから置き換える。途中で切れた `summary.txt` を残さない。 */
export async function writeSummary(dir: string, lines: readonly string[]): Promise<void> {
  const path = join(dir, "summary.txt");
  const temp = join(dir, "summary.txt.tmp");
  try {
    await writeFile(temp, `${lines.join("\n")}\n`);
  } catch (error) {
    throw new Error(`cannot write ${temp}: ${describeError(error)}`, { cause: error });
  }
  try {
    await rename(temp, path);
  } catch (error) {
    throw new Error(`cannot replace ${path}: ${describeError(error)}`, { cause: error });
  }
}

/** コマンド1つを走らせ、標準出力と標準エラーをログと画面の両方へ流す。終了コードを返す。 */
async function execute(root: string, command: readonly string[], logPath: string): Promise<number> {
  const log = await open(logPath, "w");
  try {
    return await streamProcess(command[0] ?? "", command.slice(1), root, {
      env: { CARGO_TERM_COLOR: "never" },
      handle: async (line) => {
        try {
          await log.write(line.bytes);
        } catch (error) {
          throw new Error(`cannot write ${logPath}: ${describeError(error)}`, { cause: error });
        }
        await writeScreen(line);
      },
    });
  } catch (error) {
    throw new Error(`cannot run ${command.join(" ")}: ${describeError(error)}`, { cause: error });
  } finally {
    await log.close();
  }
}

/** 1行を画面へ書く。標準出力の行は標準出力へ、標準エラーの行は標準エラーへ。 */
function writeScreen(line: OutputLine): Promise<void> {
  const stream = line.stream === "stdout" ? process.stdout : process.stderr;
  return new Promise((resolve, reject) => {
    stream.write(line.bytes, (error) => {
      if (error === null || error === undefined) {
        resolve();
      } else {
        reject(error);
      }
    });
  });
}

/** ログを読む。読めなければ空。 */
async function readLogText(path: string): Promise<string> {
  try {
    return await readFile(path, "utf8");
  } catch {
    return "";
  }
}

/** `git` の最初の行。走らせられないか、失敗か、空なら `undefined`。 */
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

/** 作業ツリーが汚れているか。`git` を走らせられないか失敗すれば、汚れていないものとする。 */
async function gitDirty(root: string): Promise<boolean> {
  try {
    const result = await runProcess("git", ["-C", root, "status", "--porcelain"], root);
    if (result.code !== 0) {
      return false;
    }
    const first = result.stdout.toString("utf8").split("\n")[0] ?? "";
    return first.trim() !== "";
  } catch {
    return false;
  }
}
