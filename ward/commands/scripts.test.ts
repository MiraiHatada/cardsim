// `pnpm ward scripts` の引数・コマンドの並び・終了コードの写し方・カードのデータの判定。
// 外部のプロセスは起こさず、純粋な関数と一時ディレクトリだけで確かめる。
import { deepStrictEqual, ok, strictEqual, throws } from "node:assert";
import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import { UsageError } from "../lib/usage.ts";
import {
  type ScriptsOptions,
  buildCommand,
  buildExit,
  cardDataPath,
  missingCardData,
  parseArguments,
  probeCommand,
  probeExit,
  run,
  usage,
} from "./scripts.ts";

/** 引数が通ったときの値。 */
function optionsOf(args: readonly string[]): ScriptsOptions {
  return parseArguments(args);
}

/** 引数が無ければ照合を回す。 */
await test("the default runs the check", () => {
  deepStrictEqual(optionsOf([]), { buildOnly: false });
});

/** `--build-only` はビルドだけを選ぶ。ほかの引数は知らない引数として断る（使い方は `run` が先に見る）。 */
await test("only the build-only flag is accepted", () => {
  deepStrictEqual(optionsOf(["--build-only"]), { buildOnly: true });
  for (const bad of [["--set", "10010"], ["check"], ["--build-only", "extra"]]) {
    throws(() => parseArguments(bad), UsageError, bad.join(" "));
  }
});

await test("help and -h are shown without running the check", async () => {
  const lines: string[] = [];
  const original = console.log;
  console.log = (message?: unknown) => {
    lines.push(String(message));
  };
  try {
    strictEqual(await run("unused", ["--help"]), 0);
    strictEqual(await run("unused", ["-h"]), 0);
  } finally {
    console.log = original;
  }
  deepStrictEqual(lines, [usage(), usage()]);
});

await test("help names the command", () => {
  ok(usage().startsWith("usage: pnpm ward scripts"));
});

/** 照合はルートのワークスペースの example を `check` 付きで起こし、ビルドは同じ example をビルドする。 */
await test("the commands name the probe example", () => {
  deepStrictEqual(probeCommand(), [
    "cargo",
    "run",
    "-q",
    "-p",
    "cardsim-parser",
    "--example",
    "probe",
    "--",
    "check",
  ]);
  deepStrictEqual(buildCommand(), [
    "cargo",
    "build",
    "-q",
    "-p",
    "cardsim-parser",
    "--example",
    "probe",
  ]);
});

/** 照合の子の0と1はそのまま、ほかの終了コードは道具の失敗として2にする。ビルドの失敗も2。 */
await test("the child exit codes are copied", () => {
  deepStrictEqual([0, 1, 2, 3].map(probeExit), [0, 1, 2, 2]);
  deepStrictEqual([0, 1, 2].map(buildExit), [0, 2, 2]);
});

/** カードのデータが無ければ、パスの入った1行を返す（呼び手は回さずに2で終われる）。置けば `undefined`。 */
await test("missing card data is named with its path", async () => {
  const root = await mkdtemp(join(tmpdir(), "ward-scripts-data-"));
  try {
    const path = join(root, "data", "fetched", "cards.json");
    strictEqual(cardDataPath(root), path);
    strictEqual(await missingCardData(root), `no card data at ${path}: fetch the cards first`);
    await mkdir(join(root, "data", "fetched"), { recursive: true });
    await writeFile(path, "{}\n");
    strictEqual(await missingCardData(root), undefined);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

/** データが無ければ、照合を起こす前に2で終わる（回せなかったことを通ったことにしない）。
 * 子を起こせば cargo の失敗でも2になるので、終了コードだけでなく、データの1行だけが出たことを見る。 */
await test("the check without card data ends with 2 before starting the probe", async () => {
  const root = await mkdtemp(join(tmpdir(), "ward-scripts-run-"));
  const errors: string[] = [];
  const original = console.error;
  console.error = (...items: unknown[]) => {
    errors.push(items.map(String).join(" "));
  };
  try {
    strictEqual(await run(root, []), 2);
  } finally {
    console.error = original;
    await rm(root, { recursive: true, force: true });
  }
  deepStrictEqual(errors, [`no card data at ${cardDataPath(root)}: fetch the cards first`]);
});
