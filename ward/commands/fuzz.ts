// `pnpm ward fuzz`：長いルールの fuzz を release で回し、結果を `out/fuzz/<時刻>/` に残す。
//
// 既定ではランダムと貪欲法で10万局、MCTSで4000局、中身を抜いた盤面の突き合わせで2万局を回す。
// `crates/probe` の `--example fuzz` をビルドし、既定の方策、`--mcts`、`--hidden` の3回回す。
// `--seed` が無ければ、時刻から作った seed で始める（`timeSeed`）。
//
// 子の標準出力と標準エラーは、ログと画面の両方へ行の単位で流す。
// `--example fuzz` は30秒ごとの経過と、落ちた局の行を標準エラーに出し、最後に `totals:` の行を標準出力に出す。
// 止められても、それまでの経過と落ちた局の行はログに残る。
//
// `summary.txt` は始めに `result: running` と `pid` を書いて作る。
// ビルドと各回（`default`・`mcts`・`hidden`）の終了時に結果を追記する。各回の結果には `totals:` の行も含める。
// 最後に合否と経過時間を書く。失敗した回があれば回の名前と失敗した局の seed（先頭20件）を記し、ログから読めた手数と理由を添える。
// 途中で止められると `result: running` のまま残るので、`pid` のプロセスが生きているかで止まったかを読む。
// 書き直しは一時ファイルから置き換えるので、途中で切れた `summary.txt` は残らない。
//
// 終了コードは、どの回も終了コード0なら0、1つでも失敗すれば1、引数が誤っていれば2。出力の形では判定しない。
// 失敗したときは、落ちた seed を1局だけ再実行するコマンドを出す。
//
// `--shard <番号>/<台数>` は各回の局数を台数で割り、台ごとに重ならない範囲の seed を割り当てる。
// `--report` は fuzz を回さずに直近の要約を出す。
import { mkdir, open, readdir, readFile, rename, stat, writeFile } from "node:fs/promises";
import { availableParallelism } from "node:os";
import { join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { parseArgs } from "node:util";

import { type ArgumentNames, startCommand } from "../lib/arguments.ts";
import { exists } from "../lib/fs.ts";
import { describeError } from "../lib/json.ts";
import { lowerPriority } from "../lib/priority.ts";
import { runProcess, streamProcess, writeOutputLine } from "../lib/process.ts";
import { UsageError } from "../lib/usage.ts";
import { fileStamp, nowUtc } from "../lib/time.ts";

/** 既定の局数（ランダムと貪欲法）。 */
const DEFAULT_GAMES = 100_000n;
/** 既定の局数（MCTS）。測定で15分に収まる数。 */
const DEFAULT_MCTS_GAMES = 4_000n;
/** 既定の局数（中身を抜いた盤面の突き合わせ）。既定の10万局の1割以内の時間に収まる数。 */
const DEFAULT_HIDDEN_GAMES = 20_000n;
/** u64 の最大値。 */
const U64_MAX = (1n << 64n) - 1n;

/** 引数の説明。`--help` で出す。 */
export function usage(): string {
  return USAGE;
}

const USAGE = [
  "usage: pnpm ward fuzz [options]",
  "",
  "  --games <N>        games with the random and greedy policies (default: 100000)",
  "  --mcts-games <N>   games with MCTS (default: 4000)",
  "  --hidden-games <N> games comparing hidden boards (default: 20000)",
  "  --seed <N>         first seed (default: made from the clock)",
  "  --shard <I>/<N>    run shard I of N (I from 0)",
  "  --report           print the latest summary under out/fuzz without running fuzz",
  "  -j <N>             run N worker threads (default: the available parallelism)",
  "  --help             show this help",
].join("\n");

/** `--shard` の番号と台数。番号は0から。 */
export interface Shard {
  readonly index: bigint;
  readonly count: bigint;
}

/** コマンドの引数。 */
export interface FuzzOptions {
  readonly games: bigint;
  readonly mctsGames: bigint;
  readonly hiddenGames: bigint;
  /** 指定が無ければ時刻から作る。 */
  readonly seed: bigint | undefined;
  readonly jobs: number;
  readonly shard: Shard | undefined;
  readonly report: boolean;
}

/** 引数を読む。誤りは `UsageError` を投げる。 */
export function parseArguments(args: readonly string[]): FuzzOptions {
  const usageLine = "usage: pnpm ward fuzz [options]";
  let gamesText: string | undefined;
  let mctsText: string | undefined;
  let hiddenText: string | undefined;
  let seedText: string | undefined;
  let shardText: string | undefined;
  let jobsText: string | undefined;
  let report = false;
  try {
    const values = parseArgs({
      args,
      options: {
        games: { type: "string" },
        "mcts-games": { type: "string" },
        "hidden-games": { type: "string" },
        seed: { type: "string" },
        shard: { type: "string" },
        report: { type: "boolean" },
        j: { type: "string", short: "j" },
      },
      allowPositionals: false,
      strict: true,
    });
    gamesText = values.values.games;
    mctsText = values.values["mcts-games"];
    hiddenText = values.values["hidden-games"];
    seedText = values.values.seed;
    shardText = values.values.shard;
    jobsText = values.values.j;
    report = values.values.report === true;
  } catch (error) {
    throw new UsageError(describeError(error), usageLine);
  }
  let games = DEFAULT_GAMES;
  if (gamesText !== undefined) {
    const parsed = parseUnsigned(gamesText, 1n);
    if (parsed === undefined) {
      throw new UsageError(`--games: a number of at least 1 is expected: ${gamesText}`, usageLine);
    }
    games = parsed;
  }
  let mctsGames = DEFAULT_MCTS_GAMES;
  if (mctsText !== undefined) {
    const parsed = parseUnsigned(mctsText, 1n);
    if (parsed === undefined) {
      throw new UsageError(
        `--mcts-games: a number of at least 1 is expected: ${mctsText}`,
        usageLine,
      );
    }
    mctsGames = parsed;
  }
  let hiddenGames = DEFAULT_HIDDEN_GAMES;
  if (hiddenText !== undefined) {
    const parsed = parseUnsigned(hiddenText, 1n);
    if (parsed === undefined) {
      throw new UsageError(
        `--hidden-games: a number of at least 1 is expected: ${hiddenText}`,
        usageLine,
      );
    }
    hiddenGames = parsed;
  }
  let seed: bigint | undefined;
  if (seedText !== undefined) {
    seed = parseUnsigned(seedText, 0n);
    if (seed === undefined) {
      throw new UsageError(
        `--seed: a number up to ${U64_MAX.toString()} is expected: ${seedText}`,
        usageLine,
      );
    }
  }
  let shard: Shard | undefined;
  if (shardText !== undefined) {
    const match = /^([0-9]+)\/([0-9]+)$/u.exec(shardText);
    const index = match === null ? undefined : parseUnsigned(match[1] ?? "", 0n);
    const count = match === null ? undefined : parseUnsigned(match[2] ?? "", 1n);
    if (index === undefined || count === undefined || index >= count) {
      throw new UsageError(
        `--shard: <index>/<count> with 0 <= index < count is expected: ${shardText}`,
        usageLine,
      );
    }
    shard = { index, count };
  }
  let jobs = availableParallelism();
  if (jobsText !== undefined) {
    const parsed = Number(jobsText);
    if (!/^[1-9][0-9]*$/u.test(jobsText) || !Number.isSafeInteger(parsed)) {
      throw new UsageError(`-j: a positive number is expected: ${jobsText}`, usageLine);
    }
    jobs = parsed;
  }
  if (shard !== undefined) {
    for (const [flag, count] of [
      ["--games", games],
      ["--mcts-games", mctsGames],
      ["--hidden-games", hiddenGames],
    ] as const) {
      if (count % shard.count !== 0n) {
        throw new UsageError(
          `--shard: ${flag} ${count.toString()} is not divisible by ${shard.count.toString()}`,
          usageLine,
        );
      }
    }
  }
  return { games, mctsGames, hiddenGames, seed, jobs, shard, report };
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

/** 1台に割り当てる局数と最初の seed。 */
export interface ShardRun {
  readonly games: bigint;
  readonly seed: bigint;
}

/** 各回の局数を台数で割る。割った後の最大局数を間隔として、台ごとに最初の seed をずらす。 */
export function shardRuns(
  runGames: readonly bigint[],
  seed: bigint,
  shard: Shard | undefined,
): readonly ShardRun[] {
  if (shard === undefined) {
    return runGames.map((games) => ({ games, seed }));
  }
  const perShard = runGames.map((games) => games / shard.count);
  const most = perShard.reduce((largest, games) => (games > largest ? games : largest), 0n);
  const start = seed + shard.index * most;
  return perShard.map((games) => ({ games, seed: start }));
}

/** `fuzz` の引数の名前。`--j` は `-j` と同じもの。 */
export const ARGUMENT_NAMES: ArgumentNames = {
  values: ["--games", "--mcts-games", "--hidden-games", "--seed", "--shard", "-j", "--j"],
  flags: ["--report"],
};

/** fuzz を回して終了コードを返す。 */
export async function run(root: string, args: readonly string[]): Promise<number> {
  // 長く回すので、自分の優先度を「通常より下」に下げる。下げるだけで上げない。
  lowerPriority();
  const start = startCommand(args, ARGUMENT_NAMES, usage());
  if (start !== undefined) {
    return start;
  }
  try {
    const options = parseArguments(args);
    if (options.report) {
      process.stdout.write(await reportForLatest(root));
      return 0;
    }
    const baseSeed = options.seed ?? timeSeed();
    const ranges = shardRuns(
      [options.games, options.mctsGames, options.hiddenGames],
      baseSeed,
      options.shard,
    );
    const defaultRange = ranges[0] ?? { games: options.games, seed: baseSeed };
    const mctsRange = ranges[1] ?? { games: options.mctsGames, seed: baseSeed };
    const hiddenRange = ranges[2] ?? { games: options.hiddenGames, seed: baseSeed };
    const most = [defaultRange, mctsRange, hiddenRange].reduce(
      (largest, range) => (range.games > largest ? range.games : largest),
      0n,
    );
    const seed = defaultRange.seed;
    if (!seedRangeFits(seed, most)) {
      const max = maxSeed(most);
      const offset = seed - baseSeed;
      const baseMax = max === undefined ? undefined : max - offset;
      if (baseMax === undefined || baseMax < 0n) {
        console.error(`${most.toString()} games overflow the agents' seeds with any seed`);
      } else {
        console.error(
          `seed ${baseSeed.toString()} with ${most.toString()} games per run overflows the agents' seeds: use a seed at most ${baseMax.toString()}`,
        );
      }
      return 2;
    }
    return await runFuzz(root, options, seed, defaultRange, mctsRange, hiddenRange);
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

/** 1回の fuzz の種類。 */
export type FuzzMode = "default" | "mcts" | "hidden";

/** 1回の fuzz。 */
interface Run {
  readonly name: string;
  readonly games: bigint;
  readonly mode: FuzzMode;
  readonly command: readonly string[];
}

/** 失敗した局のログから読み取った情報。 */
export interface LoggedFailure {
  readonly seed: bigint;
  /** `step <K>: <理由>`。行から理由を読めなければ `undefined`。 */
  readonly detail: string | undefined;
}

/** 失敗した回の名前と、その回で失敗した局の情報。 */
export interface FailedRun {
  readonly name: string;
  readonly failures: readonly LoggedFailure[];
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
    shard?: Shard,
  ): Summary {
    const body = [
      `commit ${commit}`,
      `working tree dirty: ${dirty ? "yes" : "no"}`,
      `seed ${seed.toString()}`,
    ];
    if (shard !== undefined) {
      body.push(`shard ${shard.index.toString()}/${shard.count.toString()}`);
    }
    body.push(`started ${started}`);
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

  /** 全体の経過時間と、失敗した回の名前と局の情報（全体で先頭20件）を要約に加える。 */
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
    for (const { seed, detail } of failed.flatMap((failedRun) => failedRun.failures).slice(0, 20)) {
      const why = detail === undefined ? "" : `: ${detail}`;
      this.body.push(`failed seed ${seed.toString()}${why}`);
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
  mode: FuzzMode,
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
  if (mode === "mcts") {
    command.push("--mcts");
  } else if (mode === "hidden") {
    command.push("--hidden");
  }
  return command;
}

/** 再実行の案内。作業ツリーが汚れていれば、落ちたコードはコミットに無いので切り替えない。 */
export function rerunLines(
  seeds: readonly bigint[],
  mode: FuzzMode,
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
    lines.push(`  ${fuzzCommand(1n, seed, mode, undefined).join(" ")}`);
  }
  return lines;
}

/** 行頭の `seed <N>` を落ちた局として読み、同じ seed は最初の行だけを残す。
 * `step <K>: <理由>` が続けば手数と理由も読み取る。末尾の `(last actions: …)` は除く。
 * 合否には使わず、要約と再実行の案内だけに使う。 */
export function loggedFailures(text: string): readonly LoggedFailure[] {
  const failures: LoggedFailure[] = [];
  for (const line of text.split("\n")) {
    const match = /^\s*seed ([0-9]+)(?: (step [0-9]+): (.*))?/u.exec(line);
    if (match === null) {
      continue;
    }
    const [, number = "", step, rest = ""] = match;
    const seed = BigInt(number);
    if (seed > U64_MAX || failures.some((failure) => failure.seed === seed)) {
      continue;
    }
    // 理由にも丸括弧があるので、最後の ` (last actions: ` 以降だけを除く。
    const actions = rest.lastIndexOf(" (last actions: ");
    const reason = (actions < 0 ? rest : rest.slice(0, actions)).trim();
    const detail = step === undefined || reason === "" ? undefined : `${step}: ${reason}`;
    failures.push({ seed, detail });
  }
  return failures;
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
async function runFuzz(
  root: string,
  options: FuzzOptions,
  seed: bigint,
  defaultRange: ShardRun,
  mctsRange: ShardRun,
  hiddenRange: ShardRun,
): Promise<number> {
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
    games: defaultRange.games,
    mode: "default",
    command: fuzzCommand(defaultRange.games, defaultRange.seed, "default", options.jobs),
  };
  const mctsRun: Run = {
    name: "mcts",
    games: mctsRange.games,
    mode: "mcts",
    command: fuzzCommand(mctsRange.games, mctsRange.seed, "mcts", options.jobs),
  };
  const hiddenRun: Run = {
    name: "hidden",
    games: hiddenRange.games,
    mode: "hidden",
    command: fuzzCommand(hiddenRange.games, hiddenRange.seed, "hidden", options.jobs),
  };
  const runs: readonly Run[] = [defaultRun, mctsRun, hiddenRun];
  const commit = (await gitFirstLine(root, ["rev-parse", "HEAD"])) ?? "unknown";
  const dirty = await gitDirty(root);
  const started = performance.now();
  const commands = [build, defaultRun.command, mctsRun.command, hiddenRun.command];
  const summary = Summary.start(
    commit,
    dirty,
    seed,
    nowUtc(),
    process.pid,
    commands,
    options.shard,
  );
  await writeSummary(dir, summary.lines());

  console.log(`fuzz: commit ${commit}, seed ${seed.toString()}`);
  console.log(`fuzz: output ${dir}`);
  const buildLog = join(dir, "build.log");
  console.log(`fuzz: ${build.join(" ")}`);
  let code = await execute(root, build, buildLog);
  summary.pushStep({ name: "build", games: undefined, code, log: buildLog }, undefined);
  await keepSummary(dir, summary.lines());
  if (code !== 0) {
    summary.finish((performance.now() - started) / 1000, [{ name: "build", failures: [] }]);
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
  const failedRuns: FailedRun[] = [];
  for (const round of failed) {
    const log = join(dir, `${round.name}.log`);
    failedRuns.push({ name: round.name, failures: loggedFailures(await readLogText(log)) });
  }
  summary.finish(seconds, failedRuns);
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
  const seeds = loggedFailures(await readLogText(log)).map((failure) => failure.seed);
  console.log();
  console.log(`fuzz: ${round.name} failed; the output is in ${log}`);
  if (seeds.length === 0) {
    console.log(
      `fuzz: no failed seed was reported; rerun the range with --seed ${start.toString()}`,
    );
    return;
  }
  for (const line of rerunLines(seeds, round.mode, commit, dirty)) {
    console.log(line);
  }
}

/** 回っている間の要約の書き直し。
 * 読む側が開いていて置き換えが断られても、長い fuzz を止めずに少し待って数回やり直し、それでも駄目なら警告して続ける（次の書き直しでまた試す）。 */
export async function keepSummary(
  dir: string,
  lines: readonly string[],
  wait: (milliseconds: number) => Promise<unknown> = sleep,
): Promise<void> {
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
      await wait(200);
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

/** `--report` の1行。要約が無ければこれを出す。 */
export const NO_SUMMARY_LINE = "No summary.txt was written.";

/** 要約が `result: running` なら、ログの最後の `progress:` 行と落ちた局の行（同じ行は1つだけ）を続ける。 */
export function reportOutput(summaryText: string, logs: readonly string[]): string {
  const lines = summaryText.replaceAll("\r\n", "\n").split("\n");
  if (lines.at(-1) === "") {
    lines.pop();
  }
  const body = [...lines];
  if (lines.includes("result: running")) {
    let progress: string | undefined;
    for (const log of logs) {
      for (const line of log.split("\n")) {
        if (line.startsWith("progress:")) {
          progress = line.trimEnd();
        }
      }
    }
    if (progress !== undefined) {
      body.push(progress);
    }
    const seen = new Set<string>();
    for (const log of logs) {
      for (const failure of loggedFailures(log)) {
        const detail = failure.detail === undefined ? "" : ` ${failure.detail}`;
        // どの回も同じ seed から始まるので、seed が同じでも理由が違えば別の失敗。
        seen.add(`  seed ${failure.seed.toString()}${detail}`);
      }
    }
    body.push(...seen);
  }
  return `${["```", ...body, "```"].join("\n")}\n`;
}

/** `out/fuzz/` で `summary.txt` があるディレクトリのうち、名前の日時が最も新しいものから要約を読む。 */
export async function reportForLatest(root: string): Promise<string> {
  const base = join(root, "out", "fuzz");
  let entries: string[];
  try {
    entries = await readdir(base);
  } catch {
    return `${NO_SUMMARY_LINE}\n`;
  }
  const sorted = entries.toSorted().toReversed();
  for (const entry of sorted) {
    const dir = join(base, entry);
    let summary: string;
    try {
      summary = await readFile(join(dir, "summary.txt"), "utf8");
    } catch {
      continue;
    }
    let names: string[];
    try {
      names = (await readdir(dir)).filter((name) => name.endsWith(".log"));
    } catch {
      names = [];
    }
    const dated = await Promise.all(
      names.map(async (name) => {
        try {
          const info = await stat(join(dir, name));
          return { name, mtime: info.mtimeMs };
        } catch {
          return { name, mtime: 0 };
        }
      }),
    );
    const ordered = dated.toSorted((a, b) => {
      if (a.mtime !== b.mtime) {
        return a.mtime - b.mtime;
      }
      return a.name < b.name ? -1 : a.name > b.name ? 1 : 0;
    });
    const logs = await Promise.all(ordered.map(({ name }) => readLogText(join(dir, name))));
    return reportOutput(summary, logs);
  }
  return `${NO_SUMMARY_LINE}\n`;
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
        await writeOutputLine(line);
      },
    });
  } catch (error) {
    throw new Error(`cannot run ${command.join(" ")}: ${describeError(error)}`, { cause: error });
  } finally {
    await log.close();
  }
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
