// `ward` の引数の扱いと、コマンドの実行前に適用するCPU制限。
// 引数を取らないコマンドも、使い方を求める引数だけなら0で終わる。
import { deepStrictEqual, strictEqual } from "node:assert";
import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { availableParallelism, constants as osConstants, getPriority, tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { pathToFileURL } from "node:url";

import { run } from "./cli.ts";
import { readAffinity } from "./lib/affinity.ts";
import { runProcess } from "./lib/process.ts";

await test("a command without arguments shows its usage", async () => {
  const out: string[] = [];
  const err: string[] = [];
  const log = console.log;
  const error = console.error;
  console.log = (message?: unknown) => {
    out.push(String(message));
  };
  console.error = (message?: unknown) => {
    err.push(String(message));
  };
  try {
    strictEqual(await run(["data-tests", "--help"]), 0);
    strictEqual(await run(["data-tests", "-h"]), 0);
    strictEqual(await run(["eol", "--bogus", "--help"]), 2);
  } finally {
    console.log = log;
    console.error = error;
  }
  deepStrictEqual(out, ["usage: pnpm ward data-tests", "usage: pnpm ward data-tests"]);
  deepStrictEqual(err.slice(0, 1), ["unknown argument: --bogus"]);
});

/** `git -C root <args>` を回す。失敗したらテストを失敗させる。 */
async function git(root: string, args: readonly string[]): Promise<void> {
  const result = await runProcess("git", ["-C", root, ...args], root);
  if (result.code !== 0) {
    throw new Error(`git ${args.join(" ")} failed: ${result.stderr.toString("utf8").trim()}`);
  }
}

/** このプロセスが使える論理プロセッサのうち、番号の小さい順に最大2つ。 */
function twoProcessors(): { readonly mask: bigint; readonly count: number } {
  const own = readAffinity().process;
  const first = own & -own;
  const rest = own ^ first;
  const second = rest & -rest;
  return { mask: first | second, count: second === 0n ? 1 : 2 };
}

/**
 * `root` で `ward` を実行し、親子それぞれの並列度と子の優先度を出力するプログラム。
 */
function probeProgram(root: string, args: readonly string[]): string {
  const modules = import.meta.dirname;
  const cli = JSON.stringify(pathToFileURL(join(modules, "cli.ts")).href);
  const processes = JSON.stringify(pathToFileURL(join(modules, "lib", "process.ts")).href);
  const child =
    "const os = require('node:os'); console.log(os.availableParallelism(), os.getPriority())";
  return [
    'import { availableParallelism } from "node:os";',
    `import { run } from ${cli};`,
    `import { runProcess } from ${processes};`,
    "const probe = async () => {",
    "  const count = availableParallelism();",
    `  const child = await runProcess(process.execPath, ["-e", ${JSON.stringify(child)}], ".");`,
    '  console.log(count, child.stdout.toString("utf8").trim());',
    "  return 0;",
    "};",
    'const command = { name: "probe", summary: "", takesArguments: false, run: probe };',
    `process.exitCode = await run(${JSON.stringify(args)}, { root: ${JSON.stringify(root)}, commands: [command] });`,
  ].join("\n");
}

await test("the limit of the main checkout holds for a command in a worktree and its children", async () => {
  const directory = await mkdtemp(join(tmpdir(), "ward-cli-"));
  try {
    const main = join(directory, "main");
    const worktree = join(directory, "worktree");
    await mkdir(join(main, ".agents", "loop"), { recursive: true });
    await git(main, ["init", "--quiet"]);
    await git(main, [
      "-c",
      "user.name=test",
      "-c",
      "user.email=test@invalid",
      "commit",
      "--quiet",
      "--allow-empty",
      "-m",
      "start",
    ]);
    await git(main, ["worktree", "add", "--quiet", worktree]);
    await writeFile(
      join(worktree, ".devrepo"),
      "[processors]\nlimit-file\t.agents/loop/limit.json\n",
    );
    const { mask, count } = twoProcessors();
    await writeFile(
      join(main, ".agents", "loop", "limit.json"),
      `{ "mode": "work", "processors": "0x${mask.toString(16)}", "priority": "below-normal" }\n`,
    );
    const probe = async (args: readonly string[]): Promise<string> => {
      const result = await runProcess(
        process.execPath,
        ["--input-type=module", "-e", probeProgram(worktree, args)],
        directory,
      );
      strictEqual(result.stderr.toString("utf8"), "");
      strictEqual(result.code, 0);
      return result.stdout.toString("utf8").trim();
    };
    // 親の優先度が「通常より下」よりも低ければ、子もその優先度を継ぐ。
    const priority = Math.max(getPriority(), osConstants.priority.PRIORITY_BELOW_NORMAL);
    strictEqual(
      await probe(["probe"]),
      `${count.toString()} ${count.toString()} ${priority.toString()}`,
    );
    // 制限を外す引数は、コマンドの前後どちらに書いても効く。
    const own = availableParallelism().toString();
    const free = `${own} ${own} ${getPriority().toString()}`;
    strictEqual(await probe(["probe", "--all-cores"]), free);
    strictEqual(await probe(["--all-cores", "probe"]), free);
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
});
