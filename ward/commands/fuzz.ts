// `pnpm ward fuzz`：長いルールの fuzz を release で回し、結果を `out/fuzz/<時刻>/` に残す。
//
// 既定ではランダムと貪欲法で10万局、MCTSで4000局、中身を抜いた盤面の突き合わせで2万局を回す。
// `crates/probe` の `--example fuzz` をビルドし、既定の方策、`--mcts`、`--hidden` の3回回す。
// `--seed` が無ければ、時刻から作った seed で始める（`timeSeed`）。
//
// 子の標準出力と標準エラーは、ログと画面の両方へ行の単位で流す。
// `--example fuzz` は30秒ごとの経過と落ちた局を標準エラーに、各回の集計を標準出力に出す。
// 止められても、それまでの経過と落ちた局の行はログに残る。
//
// `summary.txt` は始めに `result: running` と `pid` を書いて作る。
// ビルドと各回（`default`・`mcts`・`hidden`）の終了時に結果を追記する。
// 各回のログから `candidates:`（`hidden` を除く）・`games over 8 s:`・`slowest games:`・`totals:` の行を写す。
// 最後に合否と経過時間を書く。失敗した回があれば回の名前と失敗した局の seed（先頭20件）を記し、ログから読めた手数と理由を添える。
// 途中で止められると `result: running` のまま残るので、`pid` のプロセスが生きているかで止まったかを読む。
// 書き直しは一時ファイルから置き換えるので、途中で切れた `summary.txt` は残らない。
//
// 終了コードは、どの回も終了コード0なら0、1つでも失敗すれば1、引数が誤っていれば2。出力の形では判定しない。
// 失敗したときは、落ちた seed を1局だけ再実行するコマンドを出す。
//
// `--shard <番号>/<台数>` は各回の局数を台数で割り、台ごとに重ならない範囲の seed を割り当てる。
// `--report` は fuzz を回さずに直近の要約とログから Markdown のまとめを出す。
// 上から順に合否、落ちた局、回ごとの表、遅い局、細目を並べる。
import { mkdir, open, readdir, readFile, rename, writeFile } from "node:fs/promises";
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

  /** ビルドと各回の終了時に結果を追記する。ログに集計があれば続けて写す。 */
  pushStep(step: Step, log: ParsedLog | undefined): void {
    const games = step.games === undefined ? "" : `${step.games.toString()} games, `;
    this.body.push(`${step.name}: ${games}exit code ${step.code.toString()}, output ${step.log}`);
    if (log !== undefined) {
      this.body.push(...log.copyLines);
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

/** `totals:` の行の値。 */
export interface Totals {
  readonly games: number;
  readonly actions: number;
  readonly turns: number;
  readonly failing: number;
  readonly seconds: number;
}

/** `candidates:` の行の値。 */
export interface Candidates {
  readonly givenUp: number;
  readonly total: number;
}

/** `games over 8 s:` の行の値。 */
export interface Over8 {
  readonly count: number;
  readonly seconds: number;
}

/** `slowest games:` の1局。 */
export interface SlowGame {
  readonly seed: bigint;
  readonly seconds: number;
}

/** ログから読み取った集計値。 */
export interface LogNumbers {
  readonly totals: Totals | undefined;
  readonly candidates: Candidates | undefined;
  readonly over8: Over8 | undefined;
  readonly slowest: readonly SlowGame[] | undefined;
}

/** ログファイルごとの解析結果。 */
export interface ParsedLog {
  readonly numbers: LogNumbers;
  /** `summary.txt` に写す集計行。 */
  readonly copyLines: readonly string[];
  readonly failures: readonly LoggedFailure[];
  readonly progress: string | undefined;
  readonly lastLines: readonly string[];
}

const TOTALS_LINE =
  /^totals: games=([0-9]+) actions=([0-9]+) turns=([0-9]+) failing=([0-9]+) seconds=([0-9]+(?:\.[0-9]+)?)$/u;
const CANDIDATES_LINE = /^candidates: ([0-9]+) of ([0-9]+) hit the limit$/u;
const OVER8_LINE = /^games over 8 s: ([0-9]+), ([0-9]+(?:\.[0-9]+)?) s in total$/u;
const SLOWEST_LINE = /^slowest games: (.*)$/u;
const SLOWEST_ENTRY = /^seed ([0-9]+) ([0-9]+(?:\.[0-9]+)?) s$/u;

/** 行ごとに分ける。末尾の改行の後に空行を追加しない。 */
function textLines(text: string): readonly string[] {
  const lines = text.replaceAll("\r\n", "\n").split("\n");
  if (lines.at(-1) === "") {
    lines.pop();
  }
  return lines;
}

/** 落ちた局の seed と詳細を読む。失敗を示す行でなければ `undefined`。 */
function parseFailureLine(line: string): LoggedFailure | undefined {
  const match = /^\s*seed ([0-9]+)(?: (step [0-9]+): (.*))?/u.exec(line);
  if (match === null) {
    return undefined;
  }
  const [, number = "", step, rest = ""] = match;
  const seed = BigInt(number);
  if (seed > U64_MAX) {
    return undefined;
  }
  // 理由にも丸括弧があるので、最後の ` (last actions: ` 以降だけを除く。
  const actions = rest.lastIndexOf(" (last actions: ");
  const reason = (actions < 0 ? rest : rest.slice(0, actions)).trim();
  const detail = step === undefined || reason === "" ? undefined : `${step}: ${reason}`;
  return { seed, detail };
}

/** `slowest games:` の後ろを読む。読めない項目があれば `undefined`。 */
function parseSlowest(rest: string): readonly SlowGame[] | undefined {
  if (rest === "") {
    return [];
  }
  const games: SlowGame[] = [];
  for (const part of rest.split(", ")) {
    const match = SLOWEST_ENTRY.exec(part);
    if (match === null) {
      return undefined;
    }
    const [, seed = "0", seconds = "0"] = match;
    games.push({ seed: BigInt(seed), seconds: Number(seconds) });
  }
  return games;
}

/** 要約と `--report` に使う情報をログから読み取る。 */
export function parseLog(text: string): ParsedLog {
  const lines = textLines(text);
  let totals: Totals | undefined;
  let candidates: Candidates | undefined;
  let over8: Over8 | undefined;
  let slowest: readonly SlowGame[] | undefined;
  let totalsLine: string | undefined;
  let candidatesLine: string | undefined;
  let over8Line: string | undefined;
  let slowestLine: string | undefined;
  let progress: string | undefined;
  const failures: LoggedFailure[] = [];
  const seenSeeds = new Set<string>();
  for (const line of lines) {
    const trimmed = line.trimEnd();
    if (trimmed.startsWith("progress:")) {
      progress = trimmed;
      continue;
    }
    if (trimmed.startsWith("totals:")) {
      totalsLine = trimmed;
      const match = TOTALS_LINE.exec(trimmed);
      if (match !== null) {
        const [, games = "0", actions = "0", turns = "0", failing = "0", seconds = "0"] = match;
        totals = {
          games: Number(games),
          actions: Number(actions),
          turns: Number(turns),
          failing: Number(failing),
          seconds: Number(seconds),
        };
      }
      continue;
    }
    if (trimmed.startsWith("candidates:")) {
      candidatesLine = trimmed;
      const match = CANDIDATES_LINE.exec(trimmed);
      if (match !== null) {
        const [, givenUp = "0", total = "0"] = match;
        candidates = { givenUp: Number(givenUp), total: Number(total) };
      }
      continue;
    }
    if (trimmed.startsWith("games over 8 s:")) {
      over8Line = trimmed;
      const match = OVER8_LINE.exec(trimmed);
      if (match !== null) {
        const [, count = "0", seconds = "0"] = match;
        over8 = { count: Number(count), seconds: Number(seconds) };
      }
      continue;
    }
    if (trimmed.startsWith("slowest games:")) {
      slowestLine = trimmed;
      const match = SLOWEST_LINE.exec(trimmed);
      if (match !== null) {
        slowest = parseSlowest(match[1] ?? "");
      }
      continue;
    }
    const failure = parseFailureLine(line);
    if (failure !== undefined) {
      const key = failure.seed.toString();
      if (!seenSeeds.has(key)) {
        seenSeeds.add(key);
        failures.push(failure);
      }
    }
  }
  const copyLines = [candidatesLine, over8Line, slowestLine, totalsLine].filter(
    (line): line is string => line !== undefined,
  );
  return {
    numbers: { totals, candidates, over8, slowest },
    copyLines,
    failures,
    progress,
    lastLines: lines.slice(-20),
  };
}

/** 行頭の `seed <N>` を落ちた局として読み、同じ seed は最初の行だけを残す。
 * `step <K>: <理由>` が続けば手数と理由も読み取る。末尾の `(last actions: …)` は除く。
 * 合否には使わず、要約と再実行の案内だけに使う。 */
export function loggedFailures(text: string): readonly LoggedFailure[] {
  return parseLog(text).failures;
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
    const parsedLog = parseLog(await readLogText(log));
    summary.pushStep({ name: round.name, games: round.games, code, log }, parsedLog);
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

/** `--report` が読むログ。名前は `default.log` などのファイル名。 */
export interface ReportLog {
  readonly name: string;
  readonly text: string;
}

/** `--report` に出す各回の結果。 */
export interface RoundReport {
  readonly name: FuzzMode;
  readonly finished: boolean;
  readonly stepGames: number | undefined;
  readonly numbers: LogNumbers;
  readonly failures: readonly LoggedFailure[];
  readonly lastLines: readonly string[];
}

/** 遅い局の一覧に載せる回の名前、seed、所要時間。 */
export interface SlowestGame {
  readonly round: FuzzMode;
  readonly seed: bigint;
  readonly seconds: number;
}

/** 落ちた局とその回の名前。 */
export interface RoundFailure {
  readonly round: FuzzMode;
  readonly failure: LoggedFailure;
}

/** 失敗したビルドや、落ちた局の seed がログに無い失敗について、名前とログの末尾を残す。 */
export interface FailedLog {
  readonly name: string;
  readonly lastLines: readonly string[];
}

/** `--report` の出力に必要な情報。Markdown はこの型だけから作る。 */
export interface FuzzReport {
  readonly result: "passed" | "failed" | "running" | undefined;
  readonly elapsedSeconds: number | undefined;
  readonly rounds: readonly RoundReport[];
  readonly slowest: readonly SlowestGame[];
  readonly failures: readonly RoundFailure[];
  readonly failedLogs: readonly FailedLog[];
  readonly progress: string | undefined;
  readonly summaryText: string;
}

const ROUNDS: readonly FuzzMode[] = ["default", "mcts", "hidden"];
const LOG_NAMES = ["default.log", "mcts.log", "hidden.log", "build.log"] as const;

interface SummaryReading {
  readonly result: FuzzReport["result"];
  readonly elapsedSeconds: number | undefined;
  readonly steps: ReadonlyMap<
    string,
    { readonly games: number | undefined; readonly code: number }
  >;
  readonly failedNames: readonly string[];
}

/** `summary.txt` から終了した回の結果、全体の合否と経過時間を読み取る。 */
function parseSummary(text: string): SummaryReading {
  const steps = new Map<string, { readonly games: number | undefined; readonly code: number }>();
  const failedNames: string[] = [];
  let result: FuzzReport["result"] = undefined;
  let elapsedSeconds: number | undefined;
  for (const line of textLines(text)) {
    const step = /^([a-z]+): (?:([0-9]+) games, )?exit code ([0-9]+), output (.+)$/u.exec(line);
    if (step !== null) {
      const [, name = "", gamesText, codeText = "0"] = step;
      steps.set(name, {
        games: gamesText === undefined ? undefined : Number(gamesText),
        code: Number(codeText),
      });
      continue;
    }
    if (line.startsWith("failed: ")) {
      failedNames.push(line.slice("failed: ".length).trim());
      continue;
    }
    if (line.startsWith("result: ")) {
      const word = line.slice("result: ".length).trim();
      result = word === "passed" || word === "failed" || word === "running" ? word : undefined;
      continue;
    }
    const elapsed = /^elapsed ([0-9]+(?:\.[0-9]+)?) s$/u.exec(line);
    if (elapsed !== null) {
      elapsedSeconds = Number(elapsed[1] ?? "0");
    }
  }
  return { result, elapsedSeconds, steps, failedNames };
}

/** 要約とログの文字列から、`--report` の値を組み立てる。 */
export function buildReport(summaryText: string, logs: readonly ReportLog[]): FuzzReport {
  const summary = parseSummary(summaryText);
  const logByName = new Map(logs.map((log) => [log.name, log.text]));
  const parsedByRound = new Map<string, ParsedLog>();
  const rounds = ROUNDS.map((name) => {
    const parsed = parseLog(logByName.get(`${name}.log`) ?? "");
    parsedByRound.set(name, parsed);
    const step = summary.steps.get(name);
    return {
      name,
      finished: step !== undefined,
      stepGames: step?.games,
      numbers: parsed.numbers,
      failures: parsed.failures,
      lastLines: parsed.lastLines,
    };
  });
  const slowest = rounds
    .flatMap((round) =>
      (round.numbers.slowest ?? []).map((game) => ({
        round: round.name,
        seed: game.seed,
        seconds: game.seconds,
      })),
    )
    .toSorted((a, b) => b.seconds - a.seconds)
    .slice(0, 5);
  const failures = rounds.flatMap((round) =>
    round.failures.map((failure) => ({ round: round.name, failure })),
  );
  const failedNames = [...summary.failedNames];
  for (const [name, step] of summary.steps) {
    if (step.code !== 0 && !failedNames.includes(name)) {
      failedNames.push(name);
    }
  }
  const failedLogs: FailedLog[] = [];
  for (const name of failedNames) {
    const parsed = parsedByRound.get(name) ?? parseLog(logByName.get(`${name}.log`) ?? "");
    if (parsed.failures.length === 0) {
      failedLogs.push({ name, lastLines: parsed.lastLines });
    }
  }
  let progress: string | undefined;
  for (const round of ROUNDS) {
    const line = parsedByRound.get(round)?.progress;
    if (line !== undefined) {
      progress = line;
    }
  }
  return {
    result: summary.result,
    elapsedSeconds: summary.elapsedSeconds,
    rounds,
    slowest,
    failures,
    failedLogs,
    progress,
    summaryText,
  };
}

/** 秒に丸めて60秒未満なら秒で表す。それ以外は分に丸め、60分以上なら時間と分で表す。 */
export function formatDuration(seconds: number): string {
  const roundedSeconds = Math.round(seconds);
  if (roundedSeconds < 60) {
    return `${roundedSeconds} s`;
  }
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) {
    return `${minutes} min`;
  }
  return `${Math.floor(minutes / 60)} h ${minutes % 60} min`;
}

/** 遅い局の所要時間は秒で表す。 */
function formatSeconds(seconds: number): string {
  return `${Math.round(seconds)} s`;
}

/** 3桁ごとにカンマを入れる。 */
function formatCount(value: number): string {
  return String(value).replace(/\B(?=(\d{3})+(?!\d))/gu, ",");
}

/** 候補の探索を打ち切った割合。1%未満の差も分かるように小数第2位まで出す。 */
function formatPercent(candidates: Candidates): string {
  if (candidates.total === 0) {
    return "0.00%";
  }
  return `${((candidates.givenUp / candidates.total) * 100).toFixed(2)}%`;
}

/** コードブロックが途中で閉じないように、本文中の最長のバッククォートの並びより長い囲みを使う。 */
function codeBlock(content: string, language?: string): string {
  let longest = 0;
  for (const match of content.matchAll(/`+/gu)) {
    longest = Math.max(longest, match[0].length);
  }
  const fence = "`".repeat(Math.max(3, longest + 1));
  return `${fence}${language ?? ""}\n${content}\n${fence}`;
}

/** `FuzzReport` から `--report` の Markdown を作る。 */
export function renderReport(report: FuzzReport): string {
  const blocks: string[] = [];
  const result = report.result ?? "running";
  if (result === "passed" || result === "failed") {
    const label = result === "passed" ? "Passed" : "Failed";
    const time = report.elapsedSeconds === undefined ? "–" : formatDuration(report.elapsedSeconds);
    blocks.push(`**${label}** in ${time}`);
  } else {
    blocks.push("**Not finished**");
  }
  if (result === "running" && report.progress !== undefined) {
    blocks.push(["Last progress:", "", codeBlock(report.progress, "text")].join("\n"));
  }
  if (report.failures.length > 0) {
    const shown = report.failures.slice(0, 20).map(({ round, failure }) => {
      const detail = failure.detail === undefined ? "" : ` ${failure.detail}`;
      return `${round} seed ${failure.seed.toString()}${detail}`;
    });
    const remaining = report.failures.length - shown.length;
    if (remaining > 0) {
      shown.push(`${remaining.toString()} more failures`);
    }
    blocks.push(codeBlock(shown.join("\n"), "text"));
    const first = report.failures[0];
    if (first !== undefined) {
      blocks.push(
        [
          "Rerun one failed game:",
          "",
          codeBlock(fuzzCommand(1n, first.failure.seed, first.round, undefined).join(" ")),
        ].join("\n"),
      );
    }
  }
  for (const failed of report.failedLogs) {
    const content = [`${failed.name} (no failed seed in the log)`, ...failed.lastLines].join("\n");
    blocks.push(codeBlock(content, "text"));
  }
  const table: string[] = [
    "| Round | Games | Failing | Time | Over 8 s | Guesses given up |",
    "| --- | ---: | ---: | ---: | ---: | ---: |",
  ];
  for (const round of report.rounds) {
    if (!round.finished) {
      table.push(`| ${round.name} | – | – | – | – | – |`);
      continue;
    }
    const totals = round.numbers.totals;
    const games = totals?.games ?? round.stepGames;
    const failing = totals?.failing;
    const time = totals?.seconds;
    const over8 = round.numbers.over8?.count;
    const candidates = round.numbers.candidates;
    const guesses =
      candidates === undefined
        ? "–"
        : `${formatCount(candidates.givenUp)} of ${formatCount(candidates.total)} (${formatPercent(candidates)})`;
    const gameCell = games === undefined ? "–" : formatCount(games);
    const failingCell = failing === undefined ? "–" : formatCount(failing);
    const timeCell = time === undefined ? "–" : formatDuration(time);
    const over8Cell = over8 === undefined ? "–" : formatCount(over8);
    table.push(
      `| ${round.name} | ${gameCell} | ${failingCell} | ${timeCell} | ${over8Cell} | ${guesses} |`,
    );
  }
  blocks.push(table.join("\n"));
  const slowestTable: string[] = [
    "Slowest games:",
    "",
    "| Seed | Round | Time |",
    "| --- | --- | ---: |",
  ];
  for (const game of report.slowest) {
    slowestTable.push(
      `| \`${game.seed.toString()}\` | ${game.round} | ${formatSeconds(game.seconds)} |`,
    );
  }
  blocks.push(slowestTable.join("\n"));
  const details = [
    "<details><summary>Details</summary>",
    "",
    codeBlock(textLines(report.summaryText).join("\n"), "text"),
    "",
    "</details>",
  ].join("\n");
  blocks.push(details);
  return `${blocks.join("\n\n")}\n`;
}

/** 要約とログから `--report` の Markdown を作る。 */
export function reportOutput(summaryText: string, logs: readonly ReportLog[]): string {
  return renderReport(buildReport(summaryText, logs));
}

/** `out/fuzz/` で `summary.txt` があるディレクトリのうち、名前の日時が最も新しいものから要約とログを読む。 */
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
    const logs = await Promise.all(
      LOG_NAMES.map(async (name) => ({ name, text: await readLogText(join(dir, name)) })),
    );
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
