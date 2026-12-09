// `.cargo/config.toml` の `[env]` の読みと、環境への当て方。
import { deepStrictEqual, ok, strictEqual } from "node:assert";
import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { test } from "node:test";

import { applyCargoEnv, loadCargoEnv, parseCargoEnv } from "./cargo-env.ts";

/** 読んだ行の名前と値。 */
function names(entries: readonly { readonly name: string; readonly value: string }[]): string[] {
  return entries.map((entry) => `${entry.name}=${entry.value}`);
}

/** 例外の文。 */
function messageOf(operation: () => unknown): string {
  try {
    operation();
  } catch (error) {
    return error instanceof Error ? error.message : String(error);
  }
  throw new Error("the operation did not fail");
}

/** `NAME = "値"` の形を読む。 */
await test("a plain string is read", () => {
  const entries = parseCargoEnv('[env]\nCARDSIM_DATA_ROOT = "data"\n');
  strictEqual(entries.length, 1);
  for (const entry of entries) {
    strictEqual(entry.name, "CARDSIM_DATA_ROOT");
    strictEqual(entry.value, "data");
    strictEqual(entry.relative, false);
    strictEqual(entry.force, false);
    strictEqual(entry.line, 2);
  }
});

/** `relative` と `force` の表を読む。 */
await test("an inline table is read", () => {
  const entries = parseCargoEnv(
    '[env]\nCARDSIM_DATA_ROOT = { value = "data", relative = true, force = true }\n',
  );
  strictEqual(entries.length, 1);
  for (const entry of entries) {
    strictEqual(entry.value, "data");
    strictEqual(entry.relative, true);
    strictEqual(entry.force, true);
  }
});

/** 注と空行と、ほかの表は飛ばす。`[env]` が無ければ空。 */
await test("comments and other tables are skipped", () => {
  const text = [
    "# a comment",
    "[alias]",
    'lab = "run --manifest-path crates/eye-lab/Cargo.toml --"',
    "",
    "[env]",
    "# another comment",
    'NAME = "value" # the value',
    "",
  ].join("\n");
  deepStrictEqual(names(parseCargoEnv(text)), ["NAME=value"]);
  deepStrictEqual(parseCargoEnv('[alias]\nlab = "run"\n'), []);
});

/** `[env]` の外の見出し・複数行の配列・表の配列は、`[env]` と関係の無いものとして飛ばす。 */
await test("lines outside [env] are skipped", () => {
  const text = [
    "[build]",
    "rustflags = [",
    "  [",
    '    "-C", "target-feature=+crt-static",',
    "  ],",
    "]",
    "[[bin]]",
    'name = "tool"',
    "[target.'cfg(windows)']",
    'rustflags = ["-C", "x"]',
    "[env] # the environment",
    'CARDSIM_DATA_ROOT = "data"',
    "[alias]",
    'lab = "run"',
    "[env.extra]",
    'NAME = "not read"',
  ].join("\n");
  deepStrictEqual(names(parseCargoEnv(text)), ["CARDSIM_DATA_ROOT=data"]);
});

/** 引用符を含む見出し・表の配列・`[env.extra]` は `[env]` を閉じる。 */
await test("a quoted header and an array of tables close [env]", () => {
  const quoted = [
    "[env]",
    'A = "1"',
    "[target.'cfg(windows)']",
    "rustflags = [",
    '  ["-C", "x"],',
    "]",
    'B = "2"',
  ].join("\n");
  deepStrictEqual(names(parseCargoEnv(quoted)), ["A=1"]);
  for (const header of [
    '[target."cfg(windows)"]',
    "[target.'cfg(any(windows, unix))']",
    "[[bin]]",
    "[env.extra]",
  ]) {
    const text = ["[env]", 'A = "1"', header, 'B = "2"'].join("\n");
    deepStrictEqual(names(parseCargoEnv(text)), ["A=1"], header);
  }
});

/** `[env]` の外は、見出しの書き損じも読まない（cargo の側が落とす）。 */
await test("a broken header outside [env] is skipped", () => {
  deepStrictEqual(names(parseCargoEnv('[build\n[env]\nA = "1"\n')), ["A=1"]);
  deepStrictEqual(parseCargoEnv("[env\n"), []);
});

/** 知らない形は行の番号つきの誤りにする。 */
await test("an unknown form is an error", () => {
  for (const text of [
    "[env]\nNAME = 1\n",
    '[env]\nNAME = { value = "x", unknown = true }\n',
    "[env]\nNAME\n",
    "[env]\nNAME = { relative = true }\n",
    '[env]\nNAME = "unterminated\n',
    '[env]\nNAME = "bad \\q"\n',
    "[env]\n[env]\n",
    "[env]\nNAME = 'single'\n",
    '[env]\nNAME = { value = "x" } extra\n',
  ]) {
    const message = messageOf(() => parseCargoEnv(text));
    ok(message.includes(".cargo/config.toml:"), `${text}: ${message}`);
  }
});

/** `relative = true` の値はルートからの絶対パスにする。 */
await test("a relative value is resolved against the root", async () => {
  const root = await mkdtemp(join(tmpdir(), "ward-cargo-env-"));
  try {
    await mkdir(join(root, ".cargo"), { recursive: true });
    await writeFile(
      join(root, ".cargo", "config.toml"),
      '[env]\nCARDSIM_DATA_ROOT = { value = "data", relative = true }\n',
    );
    const entries = await loadCargoEnv(root);
    strictEqual(entries.length, 1);
    for (const entry of entries) {
      strictEqual(entry.value, resolve(root, "data"));
      strictEqual(entry.relative, true);
    }
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

/** ファイルか表が無ければ空。 */
await test("no file or no table adds nothing", async () => {
  const root = await mkdtemp(join(tmpdir(), "ward-cargo-env-"));
  try {
    deepStrictEqual(await loadCargoEnv(root), []);
    await mkdir(join(root, ".cargo"), { recursive: true });
    await writeFile(join(root, ".cargo", "config.toml"), '[alias]\nlab = "run"\n');
    deepStrictEqual(await loadCargoEnv(root), []);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

/** 環境に既にある値が勝ち、`force = true` なら `[env]` が勝つ。渡した環境を書き換える。 */
await test("the environment wins unless force is set", () => {
  const entries = parseCargoEnv(
    '[env]\nA = "from-config"\nB = { value = "from-config", force = true }\n',
  );
  const environment: Record<string, string | undefined> = {
    A: "from-environment",
    B: "from-environment",
  };
  applyCargoEnv(environment, entries);
  deepStrictEqual(environment, { A: "from-environment", B: "from-config" });
  // 名前は大文字・小文字を区別しない（Windows の環境）。
  const lower: Record<string, string | undefined> = { a: "lower" };
  applyCargoEnv(lower, entries);
  deepStrictEqual(lower, { a: "lower", B: "from-config" });
  const forced: Record<string, string | undefined> = { b: "lower" };
  applyCargoEnv(forced, parseCargoEnv('[env]\nB = { value = "from-config", force = true }\n'));
  deepStrictEqual(forced, { B: "from-config" });
});
