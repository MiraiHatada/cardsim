// `pnpm ward fuzz` の引数・要約・ログの読み・再実行のコマンド・子の出力の行分け。
// 外部のプロセスは起こさず、純粋な関数・一時ディレクトリへの書き込み・メモリ上のストリームで確かめる。
import { deepStrictEqual, ok, rejects, strictEqual, throws } from "node:assert";
import { mkdtemp, readFile, rm } from "node:fs/promises";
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
  type Step,
  Summary,
  checkedLastSeed,
  failedSeeds,
  fuzzCommand,
  keepSummary,
  maxSeed,
  parseArguments,
  rerunLines,
  seedRangeFits,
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
    seed: undefined,
    jobs: availableParallelism(),
  });
});

await test("the flags take their numbers", () => {
  deepStrictEqual(optionsOf(["--games", "7", "--mcts-games", "3", "--seed", "0", "-j", "2"]), {
    games: 7n,
    mctsGames: 3n,
    seed: 0n,
    jobs: 2,
  });
  strictEqual(optionsOf(["--j", "2"]).jobs, 2);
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
    ["--seed", "x"],
    ["--seed", (U64_MAX + 1n).toString()],
    ["-j", "0"],
    ["-j", "x"],
    ["--other"],
    ["positional"],
  ]) {
    throws(() => parseArguments(bad), UsageError, bad.join(" "));
  }
});

await test("help names the command", () => {
  ok(usage().startsWith("usage: pnpm ward fuzz"));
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
  const clean = rerunLines([42n], false, "abc", false);
  ok(clean.includes("  git switch --detach abc"));
  const dirty = rerunLines([42n], false, "abc", true);
  ok(!dirty.some((line) => line.includes("git switch")));
  ok(dirty.some((line) => line.includes("--seed 42")));
});

/** ログの失敗の行から seed を読み、見出しの `seeds 10..13` は読まない。 */
await test("the failed seeds are read from the lines", () => {
  const text =
    "3 games (seeds 10..13), 90 actions\n" +
    "1 failing games\n" +
    "  seed 12 step 4: the queue still holds work\n" +
    "  seed 12 step 5: another\n" +
    "  seed 11 step 1: replay with the same seeds differs\n";
  deepStrictEqual(failedSeeds(text), [12n, 11n]);
});

/** 再実行のコマンドは同じ方策で1局だけ回す（`--jobs` は渡さない）。 */
await test("a rerun plays one game", () => {
  deepStrictEqual(fuzzCommand(1n, 42n, false, undefined), [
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
  strictEqual(fuzzCommand(1n, 42n, true, undefined).at(-1), "--mcts");
});

/** `--jobs` は example の引数に渡る。 */
await test("the workers are passed to the example", () => {
  deepStrictEqual(fuzzCommand(100n, 7n, false, 2), [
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
  deepStrictEqual(fuzzCommand(4n, 7n, true, 2).slice(-3), ["--jobs", "2", "--mcts"]);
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

/** 落ちた回と、ログから読んだ落ちた seed が、先頭20件まで並ぶ。 */
await test("a failed run ends failed with the rounds and seeds", () => {
  const summary = Summary.start("abc", false, 7n, "started", 1, []);
  const many = Array.from({ length: 30 }, (_, index) => BigInt(index));
  summary.finish(2.0, [
    { name: "default", seeds: [12n, 11n] },
    { name: "mcts", seeds: many },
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
