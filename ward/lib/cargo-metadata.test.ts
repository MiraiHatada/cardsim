// `cargo metadata` の出力の読みと、失敗したときのエラー。
// 外部のプロセスは起こさず、記録したテキストの見本を読む。
import { deepStrictEqual, ok, strictEqual, throws } from "node:assert";
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { test } from "node:test";

import { field, metadataCommand, readMetadata } from "./cargo-metadata.ts";
/** 記録したルートのワークスペース（`ward/fixtures/` の見本）。 */
const RECORDED_ROOT_METADATA = await readFile(
  join(import.meta.dirname, "..", "fixtures", "recorded-root-metadata.json"),
  "utf8",
);

await test("the recorded metadata is read as JSON", () => {
  const metadata = readMetadata(null, true, RECORDED_ROOT_METADATA, "");
  const packages = field(metadata, "packages");
  ok(Array.isArray(packages), "the recorded metadata has packages");
  strictEqual(packages.length, 4);
});

/** `cargo metadata` はルートで起こし、色を止め、`--no-deps` と `--manifest-path` を付ける。`CARGO_TARGET_DIR` や `--target-dir` は足さない。 */
await test("the metadata command runs at the root without a target directory", () => {
  const root = "C:\\w";
  deepStrictEqual(metadataCommand(root, { manifestPath: null, noDeps: true }), {
    program: "cargo",
    args: ["--color", "never", "metadata", "--format-version", "1", "--no-deps"],
    cwd: root,
  });
  deepStrictEqual(metadataCommand(root, { manifestPath: "sub/Cargo.toml", noDeps: false }), {
    program: "cargo",
    args: [
      "--color",
      "never",
      "metadata",
      "--format-version",
      "1",
      "--manifest-path",
      "sub/Cargo.toml",
    ],
    cwd: root,
  });
});

await test("a broken manifest is an error that names it", () => {
  // マニフェストを `[workspace` だけにして記録した Cargo のエラー（パスを `sub` に置き換えた）。
  const stderr =
    "error: unclosed table, expected `]`\n --> sub\\Cargo.toml:1:11\n  |\n1 | [workspace\n  |           ^\n";
  const message = messageOf(() => readMetadata("sub/Cargo.toml", false, "", stderr));
  ok(message.startsWith("cargo metadata failed for sub/Cargo.toml: "), message);
  ok(message.includes("unclosed table"), message);
  const withoutManifest = messageOf(() => readMetadata(null, false, "", "broken"));
  ok(withoutManifest.startsWith("cargo metadata failed for Cargo.toml: "), withoutManifest);
  // 通ってもJSONとして読めなければエラー。
  throws(() => readMetadata(null, true, "not json", ""));
});

/** 例外の文。 */
function messageOf(operation: () => void): string {
  try {
    operation();
  } catch (error) {
    return error instanceof Error ? error.message : String(error);
  }
  throw new Error("the operation did not fail");
}
