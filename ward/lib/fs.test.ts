// 書き出しや合成の出力先を「空か無い」と見るときの判定。ファイルを空のディレクトリと取り違えない。
import { strictEqual } from "node:assert";
import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import { isEmptyOrMissing, isMissingFile } from "./fs.ts";

await test("only a missing path or an empty directory counts as empty", async () => {
  const root = await mkdtemp(join(tmpdir(), "ward-fs-"));
  try {
    const empty = join(root, "empty");
    await mkdir(empty);
    const full = join(root, "full");
    await mkdir(full);
    await writeFile(join(full, "item"), "");
    const file = join(root, "file");
    await writeFile(file, "");
    strictEqual(await isEmptyOrMissing(join(root, "missing")), true, "a missing path");
    strictEqual(await isEmptyOrMissing(empty), true, "an empty directory");
    strictEqual(await isEmptyOrMissing(full), false, "a directory with an item");
    strictEqual(await isEmptyOrMissing(file), false, "a file is not an empty directory");
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

/** 無いファイルの誤りだけを「無い」とし、読めない誤りと取り違えない。 */
await test("only ENOENT is a missing file", () => {
  strictEqual(isMissingFile(Object.assign(new Error("x"), { code: "ENOENT" })), true);
  strictEqual(isMissingFile(Object.assign(new Error("x"), { code: "EACCES" })), false);
  strictEqual(isMissingFile(new Error("x")), false);
  strictEqual(isMissingFile(null), false);
  strictEqual(isMissingFile("ENOENT"), false);
});
