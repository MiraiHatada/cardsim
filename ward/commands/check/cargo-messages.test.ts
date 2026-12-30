// Cargo のビルドメッセージの読みと、テストプログラムの実行のコマンドの組み立て。記録した Cargo の出力を見本にして確かめる（`ward/fixtures/check/`）。
import { deepStrictEqual, ok, strictEqual } from "node:assert";
import { tmpdir } from "node:os";
import { delimiter, join } from "node:path";
import { test } from "node:test";

import {
  type TestBinary,
  buildScriptEnv,
  builtPrograms,
  linkedDirs,
  parseBinaries,
  profileDir,
  rerunCommand,
  targetDir,
  targetKind,
  tempRoot,
  testCommandParts,
} from "./cargo-messages.ts";
import { Graph } from "./changed.ts";
import { BUILD_PROGRAM, FIXTURE_ROOT, binaryOf, messageOf } from "./testing.ts";

/** テストプログラムは、自分のパッケージの値を受け継ぐ。 */
await test("a test program gets the values of its own package", () => {
  const binary: TestBinary = {
    package: "cardsim-sample",
    target: "sample",
    kind: "integration",
    executable: join("/repo", "out", "debug", "deps", "sample.exe"),
    manifest: join("/repo", "crates", "sample", "Cargo.toml"),
    env: [
      ["CARGO_PKG_NAME", "cardsim-sample"],
      ["CARGO_PKG_VERSION", "1.2.3"],
      ["OUT_DIR", "/repo/out/sample"],
    ],
  };
  const linked = [join("/elsewhere"), join("/repo", "out", "linked")];
  const parts = testCommandParts(binary, linked);
  const value = (name: string): string | undefined => parts.env[name];
  strictEqual(value("CARGO_MANIFEST_PATH"), binary.manifest);
  strictEqual(value("CARGO_PKG_NAME"), "cardsim-sample");
  strictEqual(value("CARGO_PKG_VERSION"), "1.2.3");
  strictEqual(value("OUT_DIR"), "/repo/out/sample");
  strictEqual(value("RUST_TEST_THREADS"), "4");
  for (const name of ["TEMP", "TMP", "GIT_CEILING_DIRECTORIES"]) {
    strictEqual(value(name), join("/repo", "out", "t"), name);
  }
  for (const name of Object.keys(process.env)) {
    if (!name.startsWith("CARGO_PKG_")) {
      continue;
    }
    const written = ["CARGO_PKG_NAME", "CARGO_PKG_VERSION"].includes(name);
    if (!written) {
      strictEqual(value(name), undefined, name);
    }
  }
  const path = value("PATH") ?? "";
  const dirs = path.split(delimiter);
  deepStrictEqual(dirs.slice(0, 3), [
    join("/repo", "out", "linked"),
    join("/repo", "out", "debug"),
    join("/repo", "out", "debug", "deps"),
  ]);
});

/** Cargo がテストの実行ファイルを `build/<パッケージ>/<hash>/out` に置いても、target と一時ディレクトリを追える。 */
await test("the target and the temporary place are found under the build layout", () => {
  const root = join(tmpdir(), "ward-build-layout");
  const hash = "0123456789abcdef";
  const binary: TestBinary = {
    package: "sample",
    target: "sample",
    kind: "integration",
    executable: join(root, "target", "debug", "build", "sample", hash, "out", `sample-${hash}.exe`),
    manifest: join(root, "sample", "Cargo.toml"),
    env: [],
  };
  strictEqual(profileDir(binary.executable), join(root, "target", "debug"));
  strictEqual(targetDir(binary.executable), join(root, "target"));
  strictEqual(tempRoot(binary), join(root, "target", "t"));

  const parts = testCommandParts(binary, []);
  const dirs = (parts.env["PATH"] ?? "").split(delimiter);
  deepStrictEqual(dirs.slice(0, 2), [
    join(root, "target", "debug"),
    join(root, "target", "debug", "build", "sample", hash, "out"),
  ]);
});

/** ビルドスクリプトの `OUT_DIR` と `cargo:rustc-env` を読む。 */
await test("a build script gives its out dir and env", () => {
  const messages =
    '{"reason":"build-script-executed","package_id":"p","out_dir":"/o","env":[["A","1"]]}';
  deepStrictEqual(buildScriptEnv(messages).get("p"), [
    ["OUT_DIR", "/o"],
    ["A", "1"],
  ]);
});

/** ビルドしたバイナリは、結合テストの `CARGO_BIN_EXE_<name>` になる。 */
await test("a built program is named for the integration tests", () => {
  const messages = [
    '{"reason":"compiler-artifact","package_id":"p","profile":{"test":false},"target":{"name":"tool","kind":["bin"]},"executable":"/t/tool.exe"}',
    '{"reason":"compiler-artifact","package_id":"p","profile":{"test":true},"target":{"name":"tool","kind":["bin"]},"executable":"/t/deps/tool-1.exe"}',
    '{"reason":"compiler-artifact","package_id":"q","profile":{"test":false},"target":{"name":"lib","kind":["lib"]},"executable":null}',
  ].join("\n");
  const programs = builtPrograms(messages);
  deepStrictEqual(programs.get("p"), [["CARGO_BIN_EXE_tool", "/t/tool.exe"]]);
  ok(!programs.has("q"));
});

/** ビルドスクリプトのリンク先は、`native=<dir>` の形でも `<dir>` の形でも読む。 */
await test("linked directories lose their kind", () => {
  const messages = [
    '{"reason":"build-script-executed","linked_paths":["native=/a","/b"]}',
    '{"reason":"compiler-artifact","linked_paths":["native=/c"]}',
  ].join("\n");
  deepStrictEqual(linkedDirs(messages), ["/a", "/b"]);
});

/** 回し直しのコマンドは、そのまま打てる形にする。 */
await test("a rerun command names the target kind", () => {
  strictEqual(
    rerunCommand(binaryOf("cardsim-gui", "replay", "integration")),
    "cargo test -p cardsim-gui --test replay",
  );
  strictEqual(
    rerunCommand(binaryOf("cardsim-core", "cardsim_core", "lib")),
    "cargo test -p cardsim-core --lib",
  );
  strictEqual(
    rerunCommand(binaryOf("sample", "sample", "bin")),
    "cargo test -p sample --bin sample",
  );
  strictEqual(
    rerunCommand(binaryOf("cardsim-fetch", "fetch-cards", "example")),
    "cargo test -p cardsim-fetch --example fetch-cards",
  );
  for (const kinds of [["rlib"], ["dylib"], ["cdylib"], ["staticlib"], ["proc-macro"]]) {
    strictEqual(targetKind(kinds), "lib", kinds.join(","));
  }
});

/** 知らない種類のテストプログラムは、打てるコマンドが無いのでエラーにする。 */
await test("an unknown target kind is an error", () => {
  const message = messageOf(() => targetKind(["bench"]));
  ok(message.includes("bench"), message);
  ok(message.includes("unknown target kind"), message);
});

/** ワークスペースの記録に無いパッケージのテストプログラムは、黙って飛ばさずにエラーにする。 */
await test("a test program of an unknown package is an error", () => {
  const message = messageOf(() =>
    parseBinaries(BUILD_PROGRAM, Graph.fromMetadata(FIXTURE_ROOT, { packages: [] })),
  );
  ok(message.startsWith("a test program of an unknown package: "), message);
});
