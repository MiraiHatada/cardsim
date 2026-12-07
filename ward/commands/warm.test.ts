// `pnpm ward warm` の引数・段の順と落ちたときの止まり方・`--size` の数え方と表。
// 外部のプロセスは起こさず、本物の段の代わりに記録するものを渡し、大きさは一時ディレクトリで確かめる。
import { deepStrictEqual, ok, strictEqual } from "node:assert";
import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import {
  type StageResult,
  type WarmOptions,
  type WarmStages,
  checkArguments,
  formatGigabytes,
  parseArguments,
  runStages,
  sizeLine,
  stageLines,
  targetSize,
  warmExit,
} from "./warm.ts";

/** 引数が通ったときの値。 */
function optionsOf(args: readonly string[]): WarmOptions {
  const parsed = parseArguments(args);
  if (parsed.kind !== "ok") {
    throw new Error(parsed.kind === "error" ? parsed.message : "help");
  }
  return parsed.options;
}

/** 段の呼び出しを記録する見本。`codes` の順に終了コードを返す。 */
function recordingStages(codes: readonly number[]): {
  readonly calls: string[];
  readonly stages: WarmStages;
} {
  const calls: string[] = [];
  let next = 0;
  const code = (): number => {
    const value = codes[next] ?? 0;
    next += 1;
    return value;
  };
  return {
    calls,
    stages: {
      check: async (args) => {
        calls.push(`check ${args.join(" ")}`);
        return code();
      },
      scripts: async (args) => {
        calls.push(`scripts ${args.join(" ")}`);
        return code();
      },
    },
  };
}

/** 1段の結果を作る。 */
function row(name: string, result: StageResult["result"], code: number): StageResult {
  return { name, result, seconds: 1, code };
}

await test("the default runs the check without a base and measures nothing", () => {
  deepStrictEqual(optionsOf([]), { heavySince: undefined, size: false });
});

await test("the heavy-since base and the size flag are accepted", () => {
  deepStrictEqual(optionsOf(["--heavy-since", "main"]), { heavySince: "main", size: false });
  deepStrictEqual(optionsOf(["--heavy-since=main", "--size"]), {
    heavySince: "main",
    size: true,
  });
});

await test("unknown arguments and a repeated base are refused", () => {
  for (const bad of [
    ["--set", "base"],
    ["check"],
    ["--size", "extra"],
    ["-h"],
    ["--heavy-since", "main", "--heavy-since", "base"],
    ["--heavy-since=main", "--heavy-since=base"],
  ]) {
    strictEqual(parseArguments(bad).kind, "error", bad.join(" "));
  }
});

await test("help names the command", () => {
  const parsed = parseArguments(["--help"]);
  if (parsed.kind !== "help") {
    throw new Error("the help was not returned");
  }
  ok(parsed.message.startsWith("usage: pnpm ward warm"));
});

await test("the check gets build-only and the base", () => {
  deepStrictEqual(checkArguments({ heavySince: undefined, size: false }), ["--build-only"]);
  deepStrictEqual(checkArguments({ heavySince: "main", size: true }), [
    "--build-only",
    "--heavy-since",
    "main",
  ]);
});

await test("the stages run the check first and then the scripts build", async () => {
  const recorded = recordingStages([0, 0]);
  const rows = await runStages(recorded.stages, { heavySince: "main", size: false });
  deepStrictEqual(recorded.calls, [
    "check --build-only --heavy-since main",
    "scripts --build-only",
  ]);
  deepStrictEqual(
    rows.map((entry) => [entry.name, entry.result, entry.code]),
    [
      ["check", "passed", 0],
      ["scripts", "passed", 0],
    ],
  );
});

await test("a failed check skips the scripts and keeps its exit code", async () => {
  const recorded = recordingStages([1]);
  const rows = await runStages(recorded.stages, { heavySince: undefined, size: false });
  deepStrictEqual(recorded.calls, ["check --build-only"]);
  deepStrictEqual(
    rows.map((entry) => [entry.name, entry.result, entry.code]),
    [
      ["check", "failed", 1],
      ["scripts", "skipped", 0],
    ],
  );
  strictEqual(warmExit(rows), 1);
});

await test("a failed scripts build is the exit code", async () => {
  const recorded = recordingStages([0, 2]);
  const rows = await runStages(recorded.stages, { heavySince: undefined, size: false });
  deepStrictEqual(
    rows.map((entry) => [entry.name, entry.result, entry.code]),
    [
      ["check", "passed", 0],
      ["scripts", "failed", 2],
    ],
  );
  strictEqual(warmExit(rows), 2);
  strictEqual(warmExit([row("check", "passed", 0), row("scripts", "passed", 0)]), 0);
});

await test("the stage table names the stages and their seconds", () => {
  const rows: readonly StageResult[] = [
    { name: "check", result: "passed", seconds: 77.9, code: 0 },
    { name: "scripts", result: "passed", seconds: 0.4, code: 0 },
  ];
  deepStrictEqual(stageLines(rows), [
    "Stage    Result  Seconds",
    "-------  ------  -------",
    "check    passed  77.9",
    "scripts  passed  0.4",
  ]);
});

await test("a missing target is zero bytes", async () => {
  const root = await mkdtemp(join(tmpdir(), "ward-warm-missing-"));
  try {
    deepStrictEqual(await targetSize(join(root, "target")), {
      bytes: 0,
      children: [],
      debugChildren: [],
    });
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

await test("the size sums the files and splits them by the directories", async () => {
  const root = await mkdtemp(join(tmpdir(), "ward-warm-size-"));
  try {
    const target = join(root, "target");
    await mkdir(join(target, "debug", "deps"), { recursive: true });
    await mkdir(join(target, "internal"), { recursive: true });
    await writeFile(join(target, "a.txt"), "0123456789");
    await writeFile(join(target, "debug", "b.txt"), "01234567890123456789");
    await writeFile(join(target, "debug", "deps", "c.txt"), "012345678901234567890123456789");
    await writeFile(join(target, "internal", "d.txt"), "0123456789012345678901234567890123456789");
    deepStrictEqual(await targetSize(target), {
      bytes: 100,
      children: [
        ["debug", 50],
        ["internal", 40],
      ],
      debugChildren: [["deps", 30]],
    });
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

await test("the size line gives gigabytes and the debug breakdown", () => {
  strictEqual(formatGigabytes(2 * 1024 ** 3), "2.0 GB");
  strictEqual(
    sizeLine({ bytes: 2 * 1024 ** 3, children: [], debugChildren: [] }, false),
    "target: 2.0 GB",
  );
  strictEqual(
    sizeLine({ bytes: 2 * 1024 ** 3, children: [], debugChildren: [] }, true),
    "target: 2.0 GB (debug 0.0 GB)",
  );
  strictEqual(
    sizeLine(
      {
        bytes: 2 * 1024 ** 3,
        children: [
          ["debug", 1024 ** 3],
          ["internal", 1024 ** 3],
        ],
        debugChildren: [["deps", 512 * 1024 ** 2]],
      },
      true,
    ),
    "target: 2.0 GB (debug 1.0 GB: deps 0.5 GB)",
  );
});
