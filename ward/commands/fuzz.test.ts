// `pnpm ward fuzz` の引数・要約・ログの読み・再実行のコマンド・子の出力の行分け。
// 外部のプロセスは起こさず、純粋な関数・一時ディレクトリへの書き込み・メモリ上のストリームで確かめる。
import { deepStrictEqual, ok, rejects, strictEqual, throws } from "node:assert";
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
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
  formatDuration,
  fuzzCommand,
  keepSummary,
  loggedFailures,
  maxSeed,
  parseArguments,
  parseLog,
  reportForLatest,
  reportOutput,
  rerunLines,
  seedRangeFits,
  shardRuns,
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

/** 各回の終了時に局数・終了コード・ログの場所とログの集計行を要約に追記する。 */
await test("a step adds its line and the lines copied from its log", () => {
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
  summary.pushStep(
    run,
    parseLog(
      "candidates: 12 of 100 hit the limit\n" +
        "games over 8 s: 2, 20.5 s in total\n" +
        "slowest games: seed 9 12.5 s, seed 8 8.0 s\n" +
        "totals: games=2000 actions=10 turns=3 failing=0 seconds=4.5\n",
    ),
  );
  strictEqual(
    summary.lines().join("\n"),
    "commit abc\n" +
      "working tree dirty: no\n" +
      "seed 7\n" +
      "started started\n" +
      "pid 1\n" +
      "build: exit code 0, output out/fuzz/1/build.log\n" +
      "default: 2000 games, exit code 0, output out/fuzz/1/default.log\n" +
      "candidates: 12 of 100 hit the limit\n" +
      "games over 8 s: 2, 20.5 s in total\n" +
      "slowest games: seed 9 12.5 s, seed 8 8.0 s\n" +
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

/** ログから集計行と数値を読み取る。`hidden` のログには `candidates:` の行が無い。 */
await test("the log lines are read once into numbers and copied lines", () => {
  const parsed = parseLog(
    "candidates: 12 of 100 hit the limit\n" +
      "totals: an older line\n" +
      "  seed 4 step 1: old\n" +
      "games over 8 s: 2, 20.5 s in total\n" +
      "slowest games: seed 9 12.5 s, seed 8 8.0 s\n" +
      "totals: games=2000 actions=10 turns=3 failing=0 seconds=4.5\n",
  );
  deepStrictEqual(parsed.numbers.totals, {
    games: 2000,
    actions: 10,
    turns: 3,
    failing: 0,
    seconds: 4.5,
  });
  deepStrictEqual(parsed.numbers.candidates, { givenUp: 12, total: 100 });
  deepStrictEqual(parsed.numbers.over8, { count: 2, seconds: 20.5 });
  deepStrictEqual(parsed.numbers.slowest, [
    { seed: 9n, seconds: 12.5 },
    { seed: 8n, seconds: 8 },
  ]);
  deepStrictEqual(parsed.copyLines, [
    "candidates: 12 of 100 hit the limit",
    "games over 8 s: 2, 20.5 s in total",
    "slowest games: seed 9 12.5 s, seed 8 8.0 s",
    "totals: games=2000 actions=10 turns=3 failing=0 seconds=4.5",
  ]);
  const hidden = parseLog(
    "games over 8 s: 1, 10.4 s in total\n" +
      "slowest games: seed 7 10.4 s\n" +
      "totals: games=5 actions=2 turns=1 failing=0 seconds=3.0\n",
  );
  strictEqual(hidden.numbers.candidates, undefined);
  deepStrictEqual(hidden.copyLines, [
    "games over 8 s: 1, 10.4 s in total",
    "slowest games: seed 7 10.4 s",
    "totals: games=5 actions=2 turns=1 failing=0 seconds=3.0",
  ]);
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

/** 公開版の Nightly のログを使い、成功時の Markdown 全文を確かめる。 */
await test("a passed run is reported as a readable table", () => {
  const summary =
    "commit abc\n" +
    "working tree dirty: no\n" +
    "seed 52864154026075277\n" +
    "started 2026-12-31T00:00:00Z\n" +
    "command: cargo build --release -p cardsim-probe --example fuzz\n" +
    "pid 1\n" +
    "build: exit code 0, output out/fuzz/2026-12-31-000000/build.log\n" +
    "default: 25000 games, exit code 0, output out/fuzz/2026-12-31-000000/default.log\n" +
    "candidates: 10930 of 3192124 hit the limit\n" +
    "games over 8 s: 427, 12023.9 s in total\n" +
    "slowest games: seed 52864154026075277 339.8 s, seed 52864154026077559 229.7 s, seed 52864154026078404 186.9 s, seed 52864154026099160 167.3 s, seed 52864154026084755 159.2 s\n" +
    "totals: games=25000 actions=1571062 turns=405808 failing=0 seconds=7709.6\n" +
    "mcts: 1000 games, exit code 0, output out/fuzz/2026-12-31-000000/mcts.log\n" +
    "candidates: 395 of 148088 hit the limit\n" +
    "games over 8 s: 24, 927.2 s in total\n" +
    "slowest games: seed 52864154026075245 175.3 s, seed 52864154026075112 128.6 s, seed 52864154026075206 100.6 s, seed 52864154026075845 65.6 s, seed 52864154026075121 54.5 s\n" +
    "totals: games=1000 actions=73044 turns=20041 failing=0 seconds=538.0\n" +
    "hidden: 5000 games, exit code 0, output out/fuzz/2026-12-31-000000/hidden.log\n" +
    "games over 8 s: 1, 10.4 s in total\n" +
    "slowest games: seed 52864154026078211 10.4 s, seed 52864154026077864 3.7 s, seed 52864154026078764 2.9 s, seed 52864154026079135 1.5 s, seed 52864154026075569 1.4 s\n" +
    "totals: games=5000 actions=222850 turns=63045 failing=0 seconds=207.5\n" +
    "elapsed 8547.3 s\n" +
    "result: passed\n";
  const logs = [
    {
      name: "default.log",
      text:
        "candidates: 10930 of 3192124 hit the limit\n" +
        "games over 8 s: 427, 12023.9 s in total\n" +
        "slowest games: seed 52864154026075277 339.8 s, seed 52864154026077559 229.7 s, seed 52864154026078404 186.9 s, seed 52864154026099160 167.3 s, seed 52864154026084755 159.2 s\n" +
        "totals: games=25000 actions=1571062 turns=405808 failing=0 seconds=7709.6\n",
    },
    {
      name: "mcts.log",
      text:
        "candidates: 395 of 148088 hit the limit\n" +
        "games over 8 s: 24, 927.2 s in total\n" +
        "slowest games: seed 52864154026075245 175.3 s, seed 52864154026075112 128.6 s, seed 52864154026075206 100.6 s, seed 52864154026075845 65.6 s, seed 52864154026075121 54.5 s\n" +
        "totals: games=1000 actions=73044 turns=20041 failing=0 seconds=538.0\n",
    },
    {
      name: "hidden.log",
      text:
        "games over 8 s: 1, 10.4 s in total\n" +
        "slowest games: seed 52864154026078211 10.4 s, seed 52864154026077864 3.7 s, seed 52864154026078764 2.9 s, seed 52864154026079135 1.5 s, seed 52864154026075569 1.4 s\n" +
        "totals: games=5000 actions=222850 turns=63045 failing=0 seconds=207.5\n",
    },
  ];
  const expected = [
    "**Passed** in 2 h 22 min",
    "",
    "| Round | Games | Failing | Time | Over 8 s | Guesses given up |",
    "| --- | ---: | ---: | ---: | ---: | ---: |",
    "| default | 25,000 | 0 | 2 h 8 min | 427 | 10,930 of 3,192,124 (0.34%) |",
    "| mcts | 1,000 | 0 | 9 min | 24 | 395 of 148,088 (0.27%) |",
    "| hidden | 5,000 | 0 | 3 min | 1 | – |",
    "",
    "Slowest games:",
    "",
    "| Seed | Round | Time |",
    "| --- | --- | ---: |",
    "| `52864154026075277` | default | 340 s |",
    "| `52864154026077559` | default | 230 s |",
    "| `52864154026078404` | default | 187 s |",
    "| `52864154026075245` | mcts | 175 s |",
    "| `52864154026099160` | default | 167 s |",
    "",
    "<details><summary>Details</summary>",
    "",
    "```text",
    ...summary.trimEnd().split("\n"),
    "```",
    "",
    "</details>",
  ].join("\n");
  strictEqual(reportOutput(summary, logs), `${expected}\n`);
});

/** 丸めた結果が60秒なら分で、60分なら時間と分で表す。 */
await test("the duration rounds at 60 seconds and 60 minutes", () => {
  strictEqual(formatDuration(59.6), "1 min");
  strictEqual(formatDuration(3599), "1 h 0 min");
});

/** 失敗時は合否の下に落ちた局、再実行コマンド、回ごとの表、遅い局、細目の順に並べる。 */
await test("a failed run lists its failures, a rerun and the tables in order", () => {
  const summary =
    "commit abc\n" +
    "seed 7\n" +
    "started started\n" +
    "pid 1\n" +
    "default: 100 games, exit code 1, output out/fuzz/1/default.log\n" +
    "candidates: 2 of 10 hit the limit\n" +
    "games over 8 s: 1, 9.0 s in total\n" +
    "slowest games: seed 42 9.0 s\n" +
    "totals: games=100 actions=50 turns=10 failing=2 seconds=12.0\n" +
    "mcts: 20 games, exit code 0, output out/fuzz/1/mcts.log\n" +
    "candidates: 0 of 5 hit the limit\n" +
    "games over 8 s: 0, 0.0 s in total\n" +
    "slowest games: \n" +
    "totals: games=20 actions=10 turns=2 failing=0 seconds=3.0\n" +
    "hidden: 30 games, exit code 0, output out/fuzz/1/hidden.log\n" +
    "games over 8 s: 0, 0.0 s in total\n" +
    "slowest games: \n" +
    "totals: games=30 actions=15 turns=3 failing=0 seconds=2.0\n" +
    "elapsed 18.4 s\n" +
    "failed: default\n" +
    "failed seed 42: step 4: bad | reason ``` inside\n" +
    "failed seed 41\n" +
    "result: failed\n";
  const logs = [
    {
      name: "default.log",
      text:
        "  seed 42 step 4: bad | reason ``` inside (last actions: [EndTurn])\n" +
        "  seed 41\n" +
        "  seed 42 step 4: bad | reason ``` inside (last actions: [EndTurn])\n" +
        "candidates: 2 of 10 hit the limit\n" +
        "games over 8 s: 1, 9.0 s in total\n" +
        "slowest games: seed 42 9.0 s\n" +
        "totals: games=100 actions=50 turns=10 failing=2 seconds=12.0\n",
    },
    {
      name: "mcts.log",
      text:
        "candidates: 0 of 5 hit the limit\n" +
        "games over 8 s: 0, 0.0 s in total\n" +
        "slowest games: \n" +
        "totals: games=20 actions=10 turns=2 failing=0 seconds=3.0\n",
    },
    {
      name: "hidden.log",
      text:
        "games over 8 s: 0, 0.0 s in total\n" +
        "slowest games: \n" +
        "totals: games=30 actions=15 turns=3 failing=0 seconds=2.0\n",
    },
  ];
  const output = reportOutput(summary, logs);
  ok(output.startsWith("**Failed** in 18 s\n"));
  ok(
    output.includes(
      "````text\ndefault seed 42 step 4: bad | reason ``` inside\ndefault seed 41\n````",
    ),
  );
  ok(
    output.includes(
      "```\ncargo run --quiet --release -p cardsim-probe --example fuzz -- 1 --seed 42\n```",
    ),
  );
  ok(output.includes("| default | 100 | 2 | 12 s | 1 | 2 of 10 (20.00%) |"));
  ok(output.includes("| mcts | 20 | 0 | 3 s | 0 | 0 of 5 (0.00%) |"));
  ok(output.includes("| hidden | 30 | 0 | 2 s | 0 | – |"));
  ok(output.includes("| `42` | default | 9 s |"));
  ok(output.includes("````text\n" + summary.trimEnd() + "\n````"));
  const failureAt = output.indexOf("default seed 42");
  const rerunAt = output.indexOf("Rerun one failed game:");
  const tableAt = output.indexOf("| Round | Games |");
  const slowestAt = output.indexOf("Slowest games:");
  const detailsAt = output.indexOf("<details>");
  ok(failureAt > 0 && failureAt < rerunAt && rerunAt < tableAt);
  ok(tableAt < slowestAt && slowestAt < detailsAt);
});

/** ビルドに失敗したら `build` とログの末尾20行を出す。 */
await test("a failed round without a failed seed shows its log tail", () => {
  const summary =
    "commit abc\n" +
    "seed 7\n" +
    "build: exit code 1, output out/fuzz/1/build.log\n" +
    "elapsed 2.0 s\n" +
    "failed: build\n" +
    "result: failed\n";
  const lines = Array.from(
    { length: 25 },
    (_, index) => `line ${String(index + 1).padStart(2, "0")}`,
  );
  const output = reportOutput(summary, [{ name: "build.log", text: `${lines.join("\n")}\n` }]);
  ok(output.startsWith("**Failed** in 2 s\n"));
  ok(!output.includes("Rerun one failed game"));
  ok(output.includes("build (no failed seed in the log)\nline 06\n"));
  ok(output.includes("line 25\n"));
  ok(!output.includes("line 05"));
  ok(output.indexOf("line 25\n") < output.indexOf("| Round | Games |"));
  ok(output.includes("| default | – | – | – | – | – |"));
  ok(output.includes("| mcts | – | – | – | – | – |"));
  ok(output.includes("| hidden | – | – | – | – | – |"));
});

/** 途中で止まったら最後の `progress:` と落ちた局を出す。同じ回の同じ seed は1回だけ数え、終了した回の集計値だけを表に出す。 */
await test("a running summary shows progress, failures and finished rounds", () => {
  const summary =
    "commit abc\n" +
    "seed 7\n" +
    "default: 100 games, exit code 1, output out/fuzz/1/default.log\n" +
    "candidates: 1 of 10 hit the limit\n" +
    "games over 8 s: 0, 0.0 s in total\n" +
    "slowest games: \n" +
    "totals: games=100 actions=50 turns=10 failing=1 seconds=9.0\n" +
    "result: running\n";
  const logs = [
    {
      name: "default.log",
      text:
        "progress: 50/100 games, 0 failing, 30 s elapsed, about 30 s left\n" +
        "progress: 100/100 games, 1 failing, 60 s elapsed, about 0 s left\n" +
        "  seed 5 step 1: first (last actions: [])\n" +
        "candidates: 1 of 10 hit the limit\n" +
        "games over 8 s: 0, 0.0 s in total\n" +
        "slowest games: \n" +
        "totals: games=100 actions=50 turns=10 failing=1 seconds=9.0\n",
    },
    {
      name: "mcts.log",
      text:
        "progress: 10/20 games, 1 failing, 30 s elapsed, about 30 s left\n" +
        "  seed 5 step 1: first (last actions: [])\n" +
        "  seed 5 step 1: first (last actions: [])\n",
    },
  ];
  const output = reportOutput(summary, logs);
  ok(output.startsWith("**Not finished**\n"));
  ok(output.includes("progress: 10/20 games, 1 failing, 30 s elapsed, about 30 s left"));
  strictEqual(output.split("seed 5 step 1: first").length - 1, 2);
  ok(output.includes("default seed 5 step 1: first\n"));
  ok(output.includes("mcts seed 5 step 1: first\n"));
  ok(output.includes("| default | 100 | 1 | 9 s | 0 | 1 of 10 (10.00%) |"));
  ok(output.includes("| mcts | – | – | – | – | – |"));
  ok(output.includes("| hidden | – | – | – | – | – |"));
  const progressAt = output.indexOf("Last progress:");
  const failuresAt = output.indexOf("default seed 5");
  const tableAt = output.indexOf("| Round | Games |");
  ok(progressAt > 0 && progressAt < failuresAt && failuresAt < tableAt);
});

/** 落ちた局が20件を超えたら、先頭20件と残りの数だけを出す。 */
await test("failures past twenty are counted", () => {
  const log = Array.from(
    { length: 23 },
    (_, index) => `  seed ${index + 1} step 1: bad (last actions: [])\n`,
  ).join("");
  const summary =
    "default: 23 games, exit code 1, output out/fuzz/1/default.log\n" +
    "elapsed 1.0 s\n" +
    "failed: default\n" +
    "result: failed\n";
  const output = reportOutput(summary, [{ name: "default.log", text: log }]);
  ok(output.includes("default seed 1 step 1: bad\n"));
  ok(output.includes("default seed 20 step 1: bad\n"));
  ok(!output.includes("default seed 21"));
  ok(output.includes("3 more failures"));
});

/** ディレクトリ名の日時が最も新しい要約と同じディレクトリのログを読む。 */
await test("the latest summary is read with its logs", async () => {
  const root = await mkdtemp(join(tmpdir(), "ward-fuzz-report-"));
  try {
    const older = join(root, "out", "fuzz", "2026-01-01-000000");
    const newer = join(root, "out", "fuzz", "2026-01-02-000000");
    await mkdir(older, { recursive: true });
    await mkdir(newer, { recursive: true });
    await writeFile(join(older, "summary.txt"), "commit old\nresult: passed\n");
    await writeFile(join(newer, "summary.txt"), "commit new\nresult: running\n");
    await writeFile(join(newer, "default.log"), "progress: 10/100 games\n  seed 5 step 1: old\n");
    await writeFile(join(newer, "mcts.log"), "progress: 20/100 games\n  seed 5 step 1: old\n");
    const newerOutput = await reportForLatest(root);
    ok(newerOutput.startsWith("**Not finished**\n"));
    ok(newerOutput.includes("progress: 20/100 games"));
    ok(newerOutput.includes("default seed 5 step 1: old\n"));
    ok(newerOutput.includes("mcts seed 5 step 1: old\n"));
    await rm(join(newer, "summary.txt"));
    const olderOutput = await reportForLatest(root);
    ok(olderOutput.startsWith("**Passed** in –\n"));
    ok(olderOutput.includes("```text\ncommit old\nresult: passed\n```"));
    await rm(older, { recursive: true, force: true });
    strictEqual(await reportForLatest(root), `${NO_SUMMARY_LINE}\n`);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});
