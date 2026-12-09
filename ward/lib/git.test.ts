// `git ls-files` の一覧のテスト。本物の git を一時ディレクトリで動かす（リポジトリはテストごとに1つまで）。
import { deepStrictEqual, rejects } from "node:assert";
import { mkdtemp, mkdir, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import { listFiles } from "./git.ts";
import { runProcess } from "./process.ts";

/** テストのリポジトリを置く一時ディレクトリを作る。 */
async function temporaryDirectory(): Promise<string> {
  return await mkdtemp(join(tmpdir(), "ward-git-"));
}

/** `git -C root <args>` を回す。失敗したらテストを失敗させる。 */
async function git(root: string, args: readonly string[]): Promise<void> {
  const result = await runProcess("git", ["-C", root, ...args], root);
  if (result.code !== 0) {
    throw new Error(`git ${args.join(" ")} failed: ${result.stderr.toString("utf8").trim()}`);
  }
}

/** 空のリポジトリを作る。 */
async function newRepository(): Promise<string> {
  const root = await temporaryDirectory();
  await git(root, ["init", "--quiet"]);
  return root;
}

await test("untracked files are listed without the ignored ones", async () => {
  const root = await newRepository();
  try {
    await writeFile(join(root, ".gitignore"), "*.log\n");
    await writeFile(join(root, "new.txt"), "new\n");
    await writeFile(join(root, "ignored.log"), "ignored\n");
    await mkdir(join(root, "sub"));
    await writeFile(join(root, "sub", "a.txt"), "a\n");
    const listed = (await listFiles(root, "untracked")).toSorted();
    deepStrictEqual(listed, [".gitignore", "new.txt", "sub/a.txt"]);
    // パスの絞り込みは `--` の後ろのパスだけを返す。
    deepStrictEqual((await listFiles(root, "untracked", ["sub"])).toSorted(), ["sub/a.txt"]);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

await test("a non-ASCII path is listed as it is", async () => {
  const root = await newRepository();
  try {
    await mkdir(join(root, "検査"));
    await writeFile(join(root, "検査", "日本語.txt"), "text\n");
    await git(root, ["add", "--", "検査/日本語.txt"]);
    deepStrictEqual((await listFiles(root, "tracked")).toSorted(), ["検査/日本語.txt"]);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

await test("a failing git is an error with its standard error", async () => {
  const root = await temporaryDirectory();
  try {
    await rejects(listFiles(root, "tracked"), { message: /^git ls-files failed: fatal: / });
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});
