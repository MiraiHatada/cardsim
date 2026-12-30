// `pnpm ward fuzz` の引数・要約・ログの読み・再実行のコマンド・子の出力の行分け。
// 外部のプロセスは起こさず、純粋な関数・一時ディレクトリへの書き込み・メモリ上のストリームで確かめる。
import { deepStrictEqual, ok, rejects, strictEqual, throws } from "node:assert";
import { mkdir, mkdtemp, readFile, rm, utimes, writeFile } from "node:fs/promises";
import { availableParallelism } from "node:os";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { Readable } from "node:stream";
import { test } from "node:test";

import { helpRequested, unknownArgument } from "../lib/arguments.ts";
import { relayLines } from "../lib/process.ts";
import { UsageError } from "../lib/usage.ts";
import {
  ARGUMENT_NAMES,
  type FuzzOptions,
  type LoggedFailure,
  NO_SUMMARY_LINE,
  type Step,
  Summary,
  checkedLastSeed,
  fuzzCommand,
  keepSummary,
  loggedFailures,
  maxSeed,
  parseArguments,
  reportForLatest,
  reportOutput,
  rerunLines,
  seedRangeFits,
  shardRuns,
  totalsOf,
  usage,
  writeSummary,
} from "./fuzz.ts";

const U64_MAX = (1n << 64n) - 1n;

/** 引数が通ったときの値。 */
function optionsOf(args: readonly string[]): FuzzOptions {
  return parseArguments(args);
}

/** 引数が無ければ既定の局数。seed は回すときに時刻から作るので `undefined`。 */
await test("the defaults are the long run", () => {
  deepStrictEqual(optionsOf([]), {
    games: 100_000n,
    mctsGames: 4_000n,
    hiddenGames: 20_000n,
    seed: undefined,
    jobs: availableParallelism(),
    shard: undefined,
    report: false,
  });
});

await test("the flags take their numbers", () => {
  deepStrictEqual(
    optionsOf([
      "--games",
      "8",
      "--mcts-games",
      "4",
      "--hidden-games",
      "4",
      "--seed",
      "0",
      "--shard",
      "1/4",
      "-j",
      "2",
    ]),
    {
      games: 8n,
      mctsGames: 4n,
      hiddenGames: 4n,
      seed: 0n,
      jobs: 2,
      shard: { index: 1n, count: 4n },
      report: false,
    },
  );
  strictEqual(optionsOf(["--j", "2"]).jobs, 2);
  strictEqual(optionsOf(["--report"]).report, true);
});

/** `--report` の直後の `--help` は引数の値ではなくヘルプの指定。 */
await test("help after the report flag is still help", () => {
  strictEqual(helpRequested(["--report", "--help"], ARGUMENT_NAMES), true);
});

/** `--j` は `-j` と同じ引数で、知らない引数にしない。 */
await test("the long job flag is known", () => {
  strictEqual(unknownArgument(["--j", "2"], ARGUMENT_NAMES), undefined);
  strictEqual(helpRequested(["--j", "2"], ARGUMENT_NAMES), false);
  strictEqual(helpRequested(["-j", "2", "--help"], ARGUMENT_NAMES), true);
});

/** 局数の0と、数でない値と、知らない引数は断る。 */
await test("bad arguments are refused", () => {
  for (const bad of [
    ["--games"],
    ["--games", "0"],
    ["--games", "x"],
    ["--mcts-games", "0"],
    ["--mcts-games", "x"],
    ["--hidden-games", "0"],
    ["--hidden-games", "x"],
    ["--seed", "x"],
    ["--seed", (U64_MAX + 1n).toString()],
    ["-j", "0"],
    ["-j", "x"],
    ["--shard", "1"],
    ["--shard", "0/0"],
    ["--shard", "4/4"],
    ["--shard", "-1/4"],
    ["--shard", "a/4"],
    ["--shard", "1/x"],
    ["--games", "7", "--shard", "0/2"],
    ["--mcts-games", "3", "--shard", "0/2"],
    ["--hidden-games", "3", "--shard", "0/2"],
    ["--other"],
    ["positional"],
  ]) {
    throws(() => parseArguments(bad), UsageError, bad.join(" "));
  }
});

await test("help names the command", () => {
  ok(usage().startsWith("usage: pnpm ward fuzz"));
  ok(usage().includes("--shard"));
  ok(usage().includes("--report"));
  ok(usage().includes("--hidden-games"));
});

/** 12桁の `run_id` から4台に割り当てる seed の範囲を確かめる。 */
await test("a shard divides each run and offsets its seed by the largest share", () => {
  const runId = 999_999_999_999n;
  const seed = runId * 1_000_000n;
  const starts = [0n, 1n, 2n, 3n].map((index) => {
    const runs = shardRuns([100_000n, 4_000n, 20_000n], seed, { index, count: 4n });
    deepStrictEqual(runs, [
      { games: 25_000n, seed: seed + index * 25_000n },
      { games: 1_000n, seed: seed + index * 25_000n },
      { games: 5_000n, seed: seed + index * 25_000n },
    ]);
    return runs[0]?.seed;
  });
  deepStrictEqual(starts, [
    999_999_999_999_000_000n,
    999_999_999_999_025_000n,
    999_999_999_999_050_000n,
    999_999_999_999_075_000n,
  ]);
  deepStrictEqual(shardRuns([7n, 3n], 5n, undefined), [
    { games: 7n, seed: 5n },
    { games: 3n, seed: 5n },
  ]);
});

/** 最後の局の seed と、`Agent` の seed が u64 に収まること。 */
await test("the last seed must fit", () => {
  strictEqual(checkedLastSeed(10n, 3n), 12n);
  strictEqual(checkedLastSeed(U64_MAX, 1n), U64_MAX);
  strictEqual(checkedLastSeed(U64_MAX, 2n), undefined);
  strictEqual(checkedLastSeed(0n, 0n), undefined);
  strictEqual(seedRangeFits(0n, 2n), true);
  strictEqual(seedRangeFits(U64_MAX / 2n, 2n), false);
  strictEqual(maxSeed(2n), U64_MAX / 2n - 1n);
});

/** どの seed でもあふれる局数は、例外を投げず `undefined` になる。 */
await test("too many games have no seed", () => {
  strictEqual(maxSeed(U64_MAX), undefined);
  strictEqual(seedRangeFits(0n, U64_MAX), false);
});

/** きれいな作業ツリーではコミットへ切り替える。汚れていれば切り替えない。 */
await test("a rerun switches only from a clean tree", () => {
  const clean = rerunLines([42n], "default", "abc", false);
  ok(clean.includes("  git switch --detach abc"));
  const dirty = rerunLines([42n], "default", "abc", true);
  ok(!dirty.some((line) => line.includes("git switch")));
  ok(dirty.some((line) => line.includes("--seed 42")));
  const hidden = rerunLines([42n], "hidden", "abc", false);
  ok(hidden.some((line) => line.includes("--seed 42 --hidden")));
});

/** ログから作った要約のうち、失敗した局の seed を記した行。 */
function failedLines(log: string): readonly string[] {
  const summary = Summary.start("abc", false, 7n, "started", 1, []);
  summary.finish(1.0, [{ name: "default", failures: loggedFailures(log) }]);
  return summary.lines().filter((line) => line.startsWith("failed seed "));
}

/** 失敗時のログと最後の一覧に同じ seed が出ても要約には1行だけ書く。行動の一覧は含めない。
 * 見出しの `seeds 10..13` は失敗した局に数えない。 */
await test("a failed seed is written once with its step and reason", () => {
  const log =
    "  seed 12 step 4: the queue still holds work (last actions: [EndTurn])\n" +
    "  seed 11 step 1: replay with the same seeds differs (last actions: [])\n" +
    "3 games (seeds 10..13), 90 actions, 12 turns\n" +
    "2 failing games\n" +
    "  seed 11 step 1: replay with the same seeds differs (last actions: [])\n" +
    "  seed 12 step 4: the queue still holds work (last actions: [EndTurn])\n";
  deepStrictEqual(failedLines(log), [
    "failed seed 12: step 4: the queue still holds work",
    "failed seed 11: step 1: replay with the same seeds differs",
  ]);
});

/** 理由に丸括弧や `seed` があっても理由を途中で切らず、失敗した局の seed を取り違えない。
 * panic のメッセージが複数行にわたる例では、1行目だけを理由にする。 */
await test("a reason keeps its parentheses and the word seed", () => {
  const log =
    "  seed 5 step 30: life 21 exceeds the max (20) of seed 99 (last actions: [EndTurn, EndTurn])\n" +
    "  seed 6 step 0: panic: no candidate (seed 98) (last actions: [])\n" +
    "  seed 8 step 0: panic: assertion `left == right` failed\n" +
    "  left: seed 97\n" +
    " right: 2 (last actions: [])\n";
  deepStrictEqual(failedLines(log), [
    "failed seed 5: step 30: life 21 exceeds the max (20) of seed 99",
    "failed seed 6: step 0: panic: no candidate (seed 98)",
    "failed seed 8: step 0: panic: assertion `left == right` failed",
  ]);
});

/** 手数か理由を読み取れないときは seed だけを書く。 */
await test("a line without a reason gives only the seed", () => {
  const log = "  seed 13\n  seed 14 step 2:\n  seed 15 step 3:  (last actions: [EndTurn])\n";
  deepStrictEqual(failedLines(log), ["failed seed 13", "failed seed 14", "failed seed 15"]);
});

/** 再実行のコマンドは同じ方策で1局だけ回す（`--jobs` は渡さない）。 */
await test("a rerun plays one game", () => {
  deepStrictEqual(fuzzCommand(1n, 42n, "default", undefined), [
    "cargo",
    "run",
    "--quiet",
    "--release",
    "-p",
    "cardsim-probe",
    "--example",
    "fuzz",
    "--",
    "1",
    "--seed",
    "42",
  ]);
  strictEqual(fuzzCommand(1n, 42n, "mcts", undefined).at(-1), "--mcts");
  strictEqual(fuzzCommand(1n, 42n, "hidden", undefined).at(-1), "--hidden");
});

/** `--jobs` は example の引数に渡る。 */
await test("the workers are passed to the example", () => {
  deepStrictEqual(fuzzCommand(100n, 7n, "default", 2), [
    "cargo",
    "run",
    "--quiet",
    "--release",
    "-p",
    "cardsim-probe",
    "--example",
    "fuzz",
    "--",
    "100",
    "--seed",
    "7",
    "--jobs",
    "2",
  ]);
  deepStrictEqual(fuzzCommand(4n, 7n, "mcts", 2).slice(-3), ["--jobs", "2", "--mcts"]);
  deepStrictEqual(fuzzCommand(4n, 7n, "hidden", 2).slice(-3), ["--jobs", "2", "--hidden"]);
});

/** 始めの要約は `result: running` と `pid` を持ち、止まったかをプロセスIDで読める。 */
await test("the summary starts running with the pid", () => {
  const commands = [
    ["cargo", "build", "--release"],
    ["cargo", "run", "fuzz"],
  ];
  const summary = Summary.start("abc", true, 42n, "2026-11-22T01:02:03Z", 1234, commands);
  strictEqual(
    summary.lines().join("\n"),
    "commit abc\n" +
      "working tree dirty: yes\n" +
      "seed 42\n" +
      "started 2026-11-22T01:02:03Z\n" +
      "command: cargo build --release\n" +
      "command: cargo run fuzz\n" +
      "pid 1234\n" +
      "result: running",
  );
});

/** `--shard` の台番号は要約に書く。 */
await test("the summary names its shard", () => {
  const summary = Summary.start("abc", false, 42n, "started", 1, [], {
    index: 2n,
    count: 4n,
  });
  ok(summary.lines().includes("shard 2/4"));
});

/** 回の終わりに、局数・終了コード・ログの場所と `totals:` の行が足される。 */
await test("a step adds its line and the totals", () => {
  const summary = Summary.start("abc", false, 7n, "started", 1, []);
  const build: Step = {
    name: "build",
    games: undefined,
    code: 0,
    log: "out/fuzz/1/build.log",
  };
  summary.pushStep(build, undefined);
  const run: Step = {
    name: "default",
    games: 2000n,
    code: 0,
    log: "out/fuzz/1/default.log",
  };
  summary.pushStep(run, "totals: games=2000 actions=10 turns=3 failing=0 seconds=4.5");
  strictEqual(
    summary.lines().join("\n"),
    "commit abc\n" +
      "working tree dirty: no\n" +
      "seed 7\n" +
      "started started\n" +
      "pid 1\n" +
      "build: exit code 0, output out/fuzz/1/build.log\n" +
      "default: 2000 games, exit code 0, output out/fuzz/1/default.log\n" +
      "totals: games=2000 actions=10 turns=3 failing=0 seconds=4.5\n" +
      "result: running",
  );
});

/** 全部が終わると、経った時間と `result: passed` で終わる。 */
await test("a passed run ends passed", () => {
  const summary = Summary.start("abc", false, 7n, "started", 1, []);
  summary.finish(4.5, []);
  strictEqual(
    summary.lines().join("\n"),
    "commit abc\n" +
      "working tree dirty: no\n" +
      "seed 7\n" +
      "started started\n" +
      "pid 1\n" +
      "elapsed 4.5 s\n" +
      "result: passed",
  );
});

/** 失敗の理由を読み取れなかった局。 */
function failuresOf(seeds: readonly bigint[]): readonly LoggedFailure[] {
  return seeds.map((seed) => ({ seed, detail: undefined }));
}

/** 落ちた回と、ログから読んだ落ちた seed が、先頭20件まで並ぶ。 */
await test("a failed run ends failed with the rounds and seeds", () => {
  const summary = Summary.start("abc", false, 7n, "started", 1, []);
  const many = Array.from({ length: 30 }, (_, index) => BigInt(index));
  summary.finish(2.0, [
    { name: "default", failures: failuresOf([12n, 11n]) },
    { name: "mcts", failures: failuresOf(many) },
  ]);
  const lines = summary.lines();
  strictEqual(lines.at(-1), "result: failed");
  ok(lines.includes("failed: default"));
  ok(lines.includes("failed: mcts"));
  ok(lines.includes("failed seed 12"));
  ok(lines.includes("failed seed 11"));
  strictEqual(lines.filter((line) => line.startsWith("failed seed ")).length, 20);
  ok(lines.includes("failed seed 17"));
  ok(!lines.includes("failed seed 18"));
});

/** ログの最後の `totals:` の行を写す。無ければ `undefined`。 */
await test("the totals line is read from the log", () => {
  const text =
    "2000 games (seeds 1..2001), 10 actions\n" +
    "totals: an older line\n" +
    "  seed 4 step 1: old\n" +
    "totals: games=2000 actions=10 turns=3 failing=0 seconds=4.5\n";
  strictEqual(totalsOf(text), "totals: games=2000 actions=10 turns=3 failing=0 seconds=4.5");
  strictEqual(totalsOf("no totals here\n"), undefined);
  strictEqual(totalsOf(""), undefined);
});

/** 要約は一時ファイルから置き換わり、前の長い内容を残さない。 */
await test("the summary is replaced whole", async () => {
  const dir = await mkdtemp(join(tmpdir(), "ward-fuzz-summary-"));
  try {
    await writeSummary(dir, ["long", "lines", "here"]);
    await writeSummary(dir, ["result: passed"]);
    strictEqual(await readFile(join(dir, "summary.txt"), "utf8"), "result: passed\n");
    await rejects(readFile(join(dir, "summary.txt.tmp"), "utf8"));
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
});

/** 要約を書けないディレクトリでは、間を置いて5回試し、警告だけを出して戻る（回っている fuzz を止めない）。 */
await test("a summary that cannot be rewritten does not stop the run", async () => {
  const parent = await mkdtemp(join(tmpdir(), "ward-fuzz-missing-"));
  const missing = join(parent, "no-such-directory");
  try {
    const waits: number[] = [];
    await keepSummary(missing, ["result: running"], async (milliseconds) => {
      waits.push(milliseconds);
    });
    deepStrictEqual(waits, [200, 200, 200, 200]);
    await rejects(readFile(join(missing, "summary.txt"), "utf8"));
  } finally {
    await rm(parent, { recursive: true, force: true });
  }
});

/** 子の出力は、届いた chunk の切れ目ではなく改行で行に分ける。 */
await test("the output is split into lines as it arrives", async () => {
  const stream = Readable.from([
    Buffer.from("hel"),
    Buffer.from("lo\nwor"),
    Buffer.from("ld\n"),
    Buffer.from("tail"),
  ]);
  const lines: string[] = [];
  await relayLines(stream, "stdout", async (line) => {
    strictEqual(line.stream, "stdout");
    lines.push(line.bytes.toString("utf8"));
  });
  deepStrictEqual(lines, ["hello\n", "world\n", "tail"]);
});

/** 実行後の要約はそのままコードブロックで囲んで出す。 */
await test("a passed summary is reported as it is", () => {
  const summary = "commit abc\nseed 7\nshard 1/4\nresult: passed\n";
  strictEqual(
    reportOutput(summary, ["progress: 10/100 games\nseed 9 step 1: old\n"]),
    "```\ncommit abc\nseed 7\nshard 1/4\nresult: passed\n```\n",
  );
});

/** 実行中の要約にはログの最後の `progress:` 行を続け、落ちた局を重複なく並べる。 */
await test("a running summary adds the last progress and unique failures", () => {
  const summary = "commit abc\nseed 7\nstarted started\npid 1\nresult: running\n";
  const logs = [
    "progress: 10/100 games, 0 failing\n  seed 12 step 4: the queue still holds work (last actions: [EndTurn])\n",
    "progress: 20/100 games, 1 failing\n  seed 12 step 4: the queue still holds work (last actions: [EndTurn])\n  seed 11\n",
  ];
  strictEqual(
    reportOutput(summary, logs),
    "```\n" +
      "commit abc\n" +
      "seed 7\n" +
      "started started\n" +
      "pid 1\n" +
      "result: running\n" +
      "progress: 20/100 games, 1 failing\n" +
      "  seed 12 step 4: the queue still holds work\n" +
      "  seed 11\n" +
      "```\n",
  );
});

/** 各回は同じ seed から始まるので、回ごとに理由の違う失敗は両方とも残す。 */
await test("the same seed failing for another reason in another run is kept", () => {
  strictEqual(
    reportOutput("result: running\n", ["seed 7 step 4: first\n", "seed 7 step 9: second\n"]),
    "```\nresult: running\n  seed 7 step 4: first\n  seed 7 step 9: second\n```\n",
  );
});

/** ディレクトリ名の日時が最も新しい要約を選び、ログを更新日時の古い順に読む。 */
await test("the latest summary is read with its logs", async () => {
  const root = await mkdtemp(join(tmpdir(), "ward-fuzz-report-"));
  try {
    const older = join(root, "out", "fuzz", "2026-01-01-000000");
    const newer = join(root, "out", "fuzz", "2026-01-02-000000");
    await mkdir(older, { recursive: true });
    await mkdir(newer, { recursive: true });
    await writeFile(join(older, "summary.txt"), "commit old\nresult: passed\n");
    await writeFile(join(newer, "summary.txt"), "commit new\nresult: running\n");
    const first = join(newer, "default.log");
    const second = join(newer, "mcts.log");
    await writeFile(first, "progress: 10/100 games\n  seed 5 step 1: old\n");
    await writeFile(second, "progress: 20/100 games\n  seed 5 step 1: old\n");
    await utimes(first, new Date(1000), new Date(1000));
    await utimes(second, new Date(2000), new Date(2000));
    strictEqual(
      await reportForLatest(root),
      "```\n" +
        "commit new\n" +
        "result: running\n" +
        "progress: 20/100 games\n" +
        "  seed 5 step 1: old\n" +
        "```\n",
    );
    await rm(join(newer, "summary.txt"));
    strictEqual(await reportForLatest(root), "```\ncommit old\nresult: passed\n```\n");
    await rm(older, { recursive: true, force: true });
    strictEqual(await reportForLatest(root), `${NO_SUMMARY_LINE}\n`);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});
