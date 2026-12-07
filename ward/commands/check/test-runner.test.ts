// テストプログラムの選び方・流し方・集計。外部のプロセスは起こさず、記録した Cargo と libtest の出力を見本にして確かめる（`ward/fixtures/check/`）。
import { deepStrictEqual, ok, strictEqual } from "node:assert";
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { delimiter, join } from "node:path";
import { test } from "node:test";

import { Graph, type Program } from "./changed.ts";
import {
  type DocRun,
  type Flaky,
  HEAVY,
  type Heavy,
  type Outcome,
  type ProgramTime,
  SERIAL,
  type Scope,
  type TargetKind,
  type TestBinary,
  applyRerun,
  buildScriptEnv,
  buildSelection,
  builtPrograms,
  docSelection,
  failedTestNames,
  finishLog,
  flakyRecords,
  linkedDirs,
  mergeHeavy,
  packageArgs,
  parseBinaries,
  passedCount,
  profileDir,
  programArgs,
  rerunCommand,
  rerunPassed,
  runBinaries,
  selectBinaries,
  selectedPackagesFor,
  slowestLines,
  splitHeavy,
  summaryCounts,
  targetDir,
  targetKind,
  tempRoot,
  testCommandParts,
  testsToRerun,
  workspacePrograms,
  workspaceReport,
} from "./test-runner.ts";

/** 見本のチェックアウトのルート。 */
const FIXTURE_ROOT = "C:\\w";

/** 見本のファイルを読む。 */
async function fixture(name: string): Promise<string> {
  return await readFile(join(import.meta.dirname, "..", "..", "fixtures", "check", name), "utf8");
}

/** `cargo test --no-run --message-format=json --workspace` の記録。 */
const BUILD_WORKSPACE = await fixture("build-workspace.jsonl");
/** `cargo test --no-run --message-format=json -p a --test chosen` の記録。 */
const BUILD_PROGRAM = await fixture("build-program.jsonl");
/** `cargo test --no-run --message-format=json -p a -p cardsim-fetch` の記録。 */
const BUILD_PACKAGES = await fixture("build-packages.jsonl");
/** `cargo test --no-run --message-format=json -p cardsim-gui` の記録（`replay` だけ）。 */
const BUILD_GUI = await fixture("build-gui.jsonl");
/** 1回目で落ち、2回目で通るテスト1本の出力。 */
const FLAKY_FIRST = await fixture("libtest-flaky-first.txt");
/** 上のテストを `--exact` で回し直した出力。 */
const FLAKY_RERUN = await fixture("libtest-flaky-rerun.txt");
/** 毎回落ちるテスト1本の出力。 */
const ALWAYS_FAILS = await fixture("libtest-always-fails.txt");
/** doc テスト1本が通る出力。 */
const DOC_PASSED = await fixture("doc-passed.txt");
/** doc テスト1本が落ちる出力。 */
const DOC_FAILED = await fixture("doc-failed.txt");

/** 記録したルートのワークスペースの依存。 */
async function recordedGraph(): Promise<Graph> {
  return Graph.fromMetadata(FIXTURE_ROOT, JSON.parse(await fixture("recorded-metadata.json")));
}

/** パッケージとターゲットの組。 */
function program(packageName: string, target: string): Program {
  return { package: packageName, target };
}

/** 名前の並びを文字列にする。 */
function names(list: readonly string[]): string[] {
  return [...list];
}

/** テストプログラム。 */
function binaryOf(
  packageName: string,
  target: string,
  kind: TargetKind = "integration",
): TestBinary {
  return {
    package: packageName,
    target,
    kind,
    executable: join(FIXTURE_ROOT, "target", "debug", "deps", "x.exe"),
    manifest: join(FIXTURE_ROOT, "Cargo.toml"),
    env: [],
  };
}

/** テストプログラムの (パッケージ, ターゲット)。名前の順。 */
function pairs(binaries: readonly TestBinary[]): [string, string][] {
  return binaries
    .map((binary): [string, string] => [binary.package, binary.target])
    .toSorted((a, b) => (a[0] === b[0] ? (a[1] < b[1] ? -1 : 1) : a[0] < b[0] ? -1 : 1));
}

/** 期待する (パッケージ, ターゲット) の並び。 */
function expected(list: readonly (readonly [string, string])[]): [string, string][] {
  return list.map(([packageName, target]): [string, string] => [packageName, target]);
}

/** 記録したビルド `messages` から選ぶ。 */
async function select(
  messages: string,
  packages: readonly string[] | null,
  programs: readonly Program[],
  heavy: Heavy,
): Promise<Awaited<ReturnType<typeof selectBinaries>>> {
  return selectBinaries(messages, await recordedGraph(), packages, programs, heavy);
}

/** テストプログラム1つにかかった時間。 */
function programTime(command: string, seconds: number): ProgramTime {
  return { command, seconds };
}

/** 1項目の結果。 */
function outcome(
  packageName: string,
  target: string,
  kind: TargetKind,
  code: number,
  output: string,
): Outcome {
  return {
    binary: binaryOf(packageName, target, kind),
    passed: code === 0,
    code,
    output,
    seconds: 1.5,
  };
}

/** 例外の文を返す。 */
function messageOf(operation: () => unknown): string {
  try {
    operation();
  } catch (error) {
    return error instanceof Error ? error.message : String(error);
  }
  throw new Error("the operation did not fail");
}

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

/** 一時ファイルのディレクトリが作れないテストプログラムは、走らせずに失敗にする。 */
await test("a temporary directory that cannot be created fails the program", async () => {
  const base = await mkdtemp(join(tmpdir(), "ward-temp-file-"));
  try {
    await mkdir(join(base, "target", "debug", "deps"), { recursive: true });
    await writeFile(join(base, "target", "t"), "a file, not a directory");
    const binary: TestBinary = {
      package: "cardsim-sample",
      target: "sample",
      kind: "integration",
      executable: join(base, "target", "debug", "deps", "sample.exe"),
      manifest: join(base, "Cargo.toml"),
      env: [],
    };
    const outcomes = await runBinaries([binary], [], 2);
    strictEqual(outcomes.length, 1);
    const failed = outcomes.find((element) => !element.passed);
    ok(failed !== undefined);
    ok(failed.output.includes("cannot create the temporary directory"), failed.output);
    ok(failed.output.includes(join(base, "target", "t")), failed.output);
  } finally {
    await rm(base, { recursive: true, force: true });
  }
});

/** 飛ばした重いテストの一覧は、実行の順（パッケージ、ターゲット）に並べる。 */
await test("the skipped heavy programs are sorted like the run", () => {
  const binaries = [binaryOf("cardsim-probe", "fuzz"), binaryOf("cardsim-gui", "replay")];
  const [skipped] = splitHeavy(binaries, null, { kind: "skip" });
  deepStrictEqual(
    skipped.map((binary) => [binary.package, binary.target]),
    [
      ["cardsim-gui", "replay"],
      ["cardsim-probe", "fuzz"],
    ],
  );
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

/** 一覧の重いテストプログラムを流す範囲に従って振り分ける。 */
await test("the heavy test programs are split off unless a full check runs them", () => {
  const [packageName, target] = HEAVY[0] ?? ["", ""];
  const binaries = [
    binaryOf("cardsim-core", "cardsim_core"),
    binaryOf("cardsim-app", "cardsim_app"),
    binaryOf(packageName, target),
  ];
  const [skipped, running] = splitHeavy(binaries, null, { kind: "skip" });
  deepStrictEqual(pairs(skipped), expected([[packageName, target]]));
  strictEqual(running.length, 2);

  const [skippedRun, runningRun] = splitHeavy(binaries, null, { kind: "run" });
  strictEqual(skippedRun.length, 0);
  strictEqual(runningRun.length, 3);

  // 名指したパッケージの重いテストだけを流す。
  const only: Heavy = { kind: "packages", packages: new Set([packageName]) };
  const [skippedOnly, runningOnly] = splitHeavy(binaries, null, only);
  strictEqual(skippedOnly.length, 0);
  strictEqual(runningOnly.length, 3);
  const other: Heavy = { kind: "packages", packages: new Set(["cardsim-probe"]) };
  const [skippedOther, runningOther] = splitHeavy(binaries, null, other);
  strictEqual(skippedOther.length, 1);
  strictEqual(runningOther.length, 2);

  // 重いテストをすべて流すときも、一覧に無いテストは選んだパッケージの分だけ。
  const selected = new Set(["cardsim-core"]);
  const [skippedFull, runningFull] = splitHeavy(binaries, selected, { kind: "run" });
  strictEqual(skippedFull.length, 0);
  deepStrictEqual(
    new Set(runningFull.map((binary) => binary.package)),
    new Set(["cardsim-core", packageName]),
  );
});

/** 重いテストの範囲は、広い方に合わせる。 */
await test("heavy scopes merge to the wider one", () => {
  const app: Heavy = { kind: "packages", packages: new Set(["cardsim-app"]) };
  const probe: Heavy = { kind: "packages", packages: new Set(["cardsim-probe"]) };
  deepStrictEqual(mergeHeavy(app, probe), {
    kind: "packages",
    packages: new Set(["cardsim-app", "cardsim-probe"]),
  });
  deepStrictEqual(mergeHeavy(probe, { kind: "run" }), { kind: "run" });
  deepStrictEqual(mergeHeavy({ kind: "skip" }, app), app);
});

/** 時間の長いものから並べ、件数の見出しと秒数を付ける。 */
await test("the slowest test programs come first with their seconds", () => {
  const times = [
    programTime("cargo test -p b --test two", 2.0),
    programTime("cargo test -p a --test one", 9.5),
    programTime("cargo test -p c --test three", 2.0),
    programTime("cargo test -p z --bin three", 2.5),
    programTime("cargo test -p d --lib", 12.25),
  ];
  deepStrictEqual(slowestLines(times, 3), [
    "the 3 slowest test programs of 5:",
    "   12.2s  cargo test -p d --lib",
    "    9.5s  cargo test -p a --test one",
    "    2.5s  cargo test -p z --bin three",
  ]);
  // 同じ秒数ならコマンドの順。
  deepStrictEqual(slowestLines(times, 10), [
    "the 5 slowest test programs of 5:",
    "   12.2s  cargo test -p d --lib",
    "    9.5s  cargo test -p a --test one",
    "    2.5s  cargo test -p z --bin three",
    "    2.0s  cargo test -p b --test two",
    "    2.0s  cargo test -p c --test three",
  ]);
});

/** 回したテストプログラムが無ければ、見出しも出さない。 */
await test("no slowest list without test programs", () => {
  deepStrictEqual(slowestLines([], 5), []);
  deepStrictEqual(slowestLines([], 0), []);
});

/** `test result:` の通った数を足す。 */
await test("the passed counts are added up", () => {
  const output =
    "running 2 tests\ntest result: ok. 2 passed; 0 failed;\n" +
    "test result: FAILED. 3 passed; 1 failed;\n";
  strictEqual(passedCount(output), 5);
});

/** ワークスペース全体を流すときは、パッケージを名指さない。 */
await test("a workspace run names no packages", () => {
  deepStrictEqual(packageArgs(null), ["--workspace"]);
  deepStrictEqual(packageArgs(["cardsim-core"]), ["-p", "cardsim-core"]);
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

/** パッケージとターゲットの組から、それぞれを1回ずつ名指す `cargo test` の引数を作る。 */
await test("program arguments name each package and target once", () => {
  deepStrictEqual(programArgs([program("a", "one"), program("a", "two"), program("b", "one")]), [
    "-p",
    "a",
    "-p",
    "b",
    "--test",
    "one",
    "--test",
    "two",
  ]);
});

/** 落ちたテストの名前は、libtest が最後に出す一覧から取る。 */
await test("the failure list names the tests to rerun", () => {
  const output =
    "running 3 tests\n" +
    "test a ... FAILED\n" +
    "test b ... FAILED\n" +
    "test c ... ok\n\n" +
    "failures:\n\n" +
    "---- a stdout ----\n" +
    "thread 'a' panicked\n\n" +
    "---- b stdout ----\n" +
    "thread 'b' panicked\n\n" +
    "failures:\n    a\n    b\n\n" +
    "test result: FAILED. 1 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out\n";
  deepStrictEqual(failedTestNames(output), ["a", "b"]);
  // 出力が一覧の前で切れた、またはテストの外で落ちた。
  deepStrictEqual(
    failedTestNames("running 1 test\ntest a ... FAILED\ntest result: FAILED. 0 passed; 1 failed"),
    [],
  );
  deepStrictEqual(failedTestNames("thread 'main' panicked"), []);
  // 一覧の後ろが切れていても、読めた名前だけを返す。回し直すかの判断は `testsToRerun` が持つ。
  deepStrictEqual(failedTestNames("failures:\n    a\n    b"), ["a", "b"]);
});

/** 一覧が途中で切れた出力や、テストの失敗でない終了コードのプログラムからは、回し直す対象を作らない。 */
await test("a truncated failure list is not rerun", () => {
  const summary =
    "test result: FAILED. 1 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out\n";
  const full = `failures:\n    a\n    b\n\n${summary}`;
  deepStrictEqual(testsToRerun(full, 101), ["a", "b"]);
  // 終了コードが無い（シグナルなど）。
  deepStrictEqual(testsToRerun(full, null), []);
  // テストの中でプロセスが終わった（`process.exit(3)`）。
  deepStrictEqual(testsToRerun(full, 3), []);
  // Windows のアクセス違反（0xC0000005）。
  deepStrictEqual(testsToRerun(full, 0xc0000005 - 0x100000000), []);
  // 名前が集計の数より少ない（一覧の途中で切れた）。
  deepStrictEqual(testsToRerun(`failures:\n    a\n\n${summary}`, 101), []);
  // 集計の行が無い。
  deepStrictEqual(testsToRerun("failures:\n    a\n    b\n", 101), []);
  // 名前が集計の数より多い。
  deepStrictEqual(
    testsToRerun(
      "failures:\n    a\n    b\n\ntest result: FAILED. 2 passed; 1 failed; 0 ignored\n",
      101,
    ),
    [],
  );
  // 落ちたテストが0（テストの外で落ちた）。
  deepStrictEqual(
    testsToRerun(
      "test result: FAILED. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out\n",
      101,
    ),
    [],
  );
});

/** 回し直しの出力が選んだ名前の数だけ通ったことを示さないなら、揺れにしない。 */
await test("a rerun that runs no tests is not flaky", () => {
  ok(
    rerunPassed(
      "running 1 test\ntest a ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n",
      1,
    ),
  );
  // 名前が存在せず0件だけ回った（終了コードは0）。
  ok(
    !rerunPassed(
      "running 0 tests\n\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out; finished in 0.00s\n",
      1,
    ),
  );
  // 数が合わない。
  ok(
    !rerunPassed(
      "running 2 tests\n\ntest result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n",
      1,
    ),
  );
  // 集計が無い。
  ok(!rerunPassed("running 1 test\ntest a ... ok\n", 1));
  // 1つでも落ちた。
  ok(
    !rerunPassed(
      "test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out\n",
      1,
    ),
  );
});

/** 集計の行から `(passed, failed)` を読む。 */
await test("the summary counts are read from the last result line", () => {
  deepStrictEqual(summaryCounts("test result: ok. 1 passed; 0 failed; 0 ignored\n", "ok"), {
    passed: 1,
    failed: 0,
  });
  strictEqual(summaryCounts("no summary", "ok"), undefined);
  strictEqual(summaryCounts("test result: FAILED. x passed; 1 failed\n", "FAILED"), undefined);
});

/** ワークスペースすべてを流すときは、パッケージを名指さない。 */
await test("a workspace run names no packages", async () => {
  strictEqual(selectedPackagesFor(await recordedGraph(), { kind: "workspace" }), null);
});

/** 選んだパッケージだけを名指す。順は `cargo metadata` の順。 */
await test("only the selected packages are named", async () => {
  const scope: Scope = {
    kind: "selected",
    packages: names(["cardsim-fetch", "a"]),
    programs: [],
  };
  deepStrictEqual(selectedPackagesFor(await recordedGraph(), scope), names(["a", "cardsim-fetch"]));
});

/** ビルドは、名指したプログラムのパッケージだけを選び、重いテストをすべては流さないときだけプログラムを名指す。 */
await test("the build selection names the programs the packages or the workspace", () => {
  const chosen = [program("a", "chosen")];
  const a = names(["a"]);
  deepStrictEqual(buildSelection(a, chosen, { kind: "skip" }), ["-p", "a", "--test", "chosen"]);
  deepStrictEqual(buildSelection(a, chosen, { kind: "packages", packages: new Set(["a"]) }), [
    "-p",
    "a",
    "--test",
    "chosen",
  ]);
  deepStrictEqual(buildSelection(a, chosen, { kind: "run" }), ["--workspace"]);
  deepStrictEqual(buildSelection(names(["a", "cardsim-fetch"]), chosen, { kind: "skip" }), [
    "-p",
    "a",
    "-p",
    "cardsim-fetch",
  ]);
  deepStrictEqual(buildSelection(null, [], { kind: "skip" }), ["--workspace"]);
});

/** 名指したテストプログラムは、選んだパッケージの中にあるものだけ。 */
await test("a workspace takes only its own named programs", () => {
  const scope: Scope = {
    kind: "selected",
    packages: [],
    programs: [program("a", "chosen"), program("b", "other")],
  };
  deepStrictEqual(workspacePrograms(scope, names(["b"])), [program("b", "other")]);
  strictEqual(workspacePrograms(scope, null).length, 2);
  deepStrictEqual(workspacePrograms({ kind: "workspace" }, null), []);
});

/** 名指したテストプログラムだけを流し、そのパッケージの doc テストも回さない。 */
await test("a named test program runs alone", async () => {
  const selection = await select(BUILD_PROGRAM, names(["a"]), [program("a", "chosen")], {
    kind: "skip",
  });
  deepStrictEqual(pairs(selection.running), expected([["a", "chosen"]]));
  deepStrictEqual(selection.skipped, []);
  strictEqual(selection.docPackages.size, 0);
  const chosen = selection.running.find((binary) => binary.target === "chosen");
  ok(chosen !== undefined);
  strictEqual(chosen.kind, "integration");
  strictEqual(chosen.manifest, join(FIXTURE_ROOT, "a", "Cargo.toml"));
  strictEqual(selection.temp, join(FIXTURE_ROOT, "target", "t"));
});

/** 名指したプログラムと同じワークスペースのほかのパッケージは、テストも doc テストも流す。 */
await test("the other packages in the same workspace still run", async () => {
  const selection = await select(
    BUILD_PACKAGES,
    names(["a", "cardsim-fetch"]),
    [program("a", "chosen")],
    { kind: "skip" },
  );
  deepStrictEqual(
    pairs(selection.running),
    expected([
      ["a", "chosen"],
      ["cardsim-fetch", "cardsim_fetch"],
      ["cardsim-fetch", "fetch-cards"],
      ["cardsim-fetch", "fetch-faq"],
      ["cardsim-fetch", "fetch_robust"],
      ["cardsim-fetch", "fp"],
    ]),
  );
  const examples = selection.running
    .filter((binary) => binary.kind === "example")
    .map((binary) => rerunCommand(binary));
  deepStrictEqual(examples, [
    "cargo test -p cardsim-fetch --example fetch-cards",
    "cargo test -p cardsim-fetch --example fetch-faq",
  ]);
  deepStrictEqual(selection.skipped, []);
  deepStrictEqual(selection.docPackages, new Set(["cardsim-fetch"]));
});

/** `fullcheck` は、名指したプログラムのある差分でも、ほかの重いテストプログラムを流す。 */
await test("a full check still runs the other heavy programs", async () => {
  const selection = await select(BUILD_WORKSPACE, names(["a"]), [program("a", "chosen")], {
    kind: "run",
  });
  deepStrictEqual(
    pairs(selection.running),
    expected([
      ["a", "chosen"],
      ["cardsim-gui", "replay"],
      ["cardsim-probe", "fuzz"],
    ]),
  );
  deepStrictEqual(selection.skipped, []);
  strictEqual(selection.docPackages.size, 0);
});

/** `fullcheck` は、名指したプログラムのパッケージの重いテストプログラムも流す。 */
await test("a full check runs the named packages heavy programs", async () => {
  const selection = await select(
    BUILD_WORKSPACE,
    names(["cardsim-fetch"]),
    [program("cardsim-fetch", "fp")],
    { kind: "run" },
  );
  deepStrictEqual(
    pairs(selection.running),
    expected([
      ["cardsim-fetch", "fp"],
      ["cardsim-gui", "replay"],
      ["cardsim-probe", "fuzz"],
    ]),
  );
});

/** ワークスペースすべてを流すときも、重い一覧のテストは飛ばす。 */
await test("a workspace run skips the heavy programs", async () => {
  const selection = await select(BUILD_WORKSPACE, null, [], { kind: "skip" });
  deepStrictEqual(
    pairs(selection.running),
    expected([
      ["a", "a"],
      ["a", "chosen"],
      ["a", "other"],
      ["cardsim-fetch", "cardsim_fetch"],
      ["cardsim-fetch", "fetch_robust"],
      ["cardsim-fetch", "fp"],
      ["cardsim-probe", "cardsim_probe"],
    ]),
  );
  deepStrictEqual(
    pairs(selection.skipped),
    expected([
      ["cardsim-gui", "replay"],
      ["cardsim-probe", "fuzz"],
    ]),
  );
  const docPackages = new Set(["a", "cardsim-gui", "cardsim-fetch", "cardsim-probe"]);
  deepStrictEqual(selection.docPackages, docPackages);
  deepStrictEqual(docSelection(null, docPackages), ["--workspace"]);
  deepStrictEqual(docSelection(names(["a"]), new Set(["a"])), ["-p", "a"]);
});

/** 重いテストだけのパッケージで、テストプログラムを1つも流さなくても、doc テストを回す。 */
await test("a doctest gets a temporary directory without running programs", async () => {
  const selection = await select(BUILD_GUI, names(["cardsim-gui"]), [], { kind: "skip" });
  deepStrictEqual(selection.running, []);
  deepStrictEqual(pairs(selection.skipped), expected([["cardsim-gui", "replay"]]));
  deepStrictEqual(selection.docPackages, new Set(["cardsim-gui"]));
  strictEqual(selection.temp, join(FIXTURE_ROOT, "target", "t"));
});

/** 名指したプログラムがビルドされていなければ、黙って飛ばさずにエラーにする。 */
await test("a named program that was not built is an error", async () => {
  const message = await messageOfAsync(async () =>
    selectBinaries(BUILD_PROGRAM, await recordedGraph(), names(["a"]), [program("a", "missing")], {
      kind: "skip",
    }),
  );
  strictEqual(message, "the test program a missing was not built");
});

/** ワークスペースの記録に無いパッケージのテストプログラムは、黙って飛ばさずにエラーにする。 */
await test("a test program of an unknown package is an error", () => {
  const message = messageOf(() =>
    parseBinaries(BUILD_PROGRAM, Graph.fromMetadata(FIXTURE_ROOT, { packages: [] })),
  );
  ok(message.startsWith("a test program of an unknown package: "), message);
});

/** テストプログラムごとの出力を名前つきで並べ、通った数と doc テストの数、飛ばした重いものを集計に出す。 */
await test("the report counts the tests and lists the skipped programs", () => {
  const passed = outcome("a", "a", "lib", 0, FLAKY_RERUN);
  const doc: DocRun = { stdout: DOC_PASSED, stderr: "", success: true };
  const skipped = binaryOf("cardsim-probe", "fuzz");
  const run = workspaceReport("   Compiling a\n", [passed], doc, [skipped], []);
  const log = run.log.toString("utf8");
  strictEqual(run.code, 0, log);
  ok(log.startsWith("   Compiling a\n\n     Running a (a)\n\nrunning 1 test\n"), log);
  ok(log.includes("\n1 test programs, 1 tests passed, 1 doc tests passed\n"), log);
  ok(
    log.endsWith(
      "\n1 heavy test programs skipped (fullcheck runs them):\n    cargo test -p cardsim-probe --test fuzz\n",
    ),
    log,
  );
  strictEqual(run.skipped, 1);
  deepStrictEqual(
    run.times.map((time) => time.command),
    ["cargo test -p a --lib"],
  );
});

/** 回し直しの案内はルートからそのまま打てる形。落ちた doc テストも一覧に並べる。 */
await test("a failed run lists its reruns and the doc tests", () => {
  const doc: DocRun = { stdout: DOC_FAILED, stderr: "", success: false };
  const run = workspaceReport("", [outcome("a", "a", "lib", 101, ALWAYS_FAILS)], doc, [], []);
  const log = run.log.toString("utf8");
  strictEqual(run.code, 1);
  ok(
    log.endsWith("error: 2 targets failed:\n    cargo test -p a --lib\n    cargo test --doc\n"),
    log,
  );
});

/** 最初は落ち、回し直しで通ったテストは揺れとして報告し、プログラムは通ったものにする。 */
await test("a test that passes on the rerun is flaky", () => {
  const first = outcome("a", "a", "lib", 101, FLAKY_FIRST);
  const tests = testsToRerun(first.output, first.code);
  deepStrictEqual(tests, ["passes_on_the_second_run"]);
  const rerun = outcome("a", "a", "lib", 0, FLAKY_RERUN);
  const flaky = applyRerun(first, tests, rerun);
  ok(flaky !== undefined);
  strictEqual(first.passed, true);
  ok(first.output.includes("\n     Rerun of a (a) with --exact passed\n"), first.output);
  deepStrictEqual(flaky.tests, ["passes_on_the_second_run"]);
  strictEqual(flaky.command, "cargo test -p a --lib -- --exact passes_on_the_second_run");
  const log = finishLog("no newline", [flaky], []);
  strictEqual(
    log,
    "no newline\n\nflaky: 1 tests passed on the rerun\n    " +
      "a a: passes_on_the_second_run\n    " +
      "rerun: cargo test -p a --lib -- --exact passes_on_the_second_run\n",
  );
});

/** 毎回落ちるテストは、回し直しても失敗のまま。揺れにも数えない。 */
await test("a test that always fails stays failed", () => {
  const first = outcome("a", "a", "lib", 101, ALWAYS_FAILS);
  const tests = testsToRerun(first.output, first.code);
  deepStrictEqual(tests, ["always_fails"]);
  const rerun = outcome("a", "a", "lib", 101, ALWAYS_FAILS);
  strictEqual(applyRerun(first, tests, rerun), undefined);
  strictEqual(first.passed, false);
  ok(first.output.includes("\n     Rerun of a (a) with --exact failed\n"), first.output);
  strictEqual(finishLog("", [], []), "");
});

/** 揺れの記録は、揺れたテスト1つにつき1行。 */
await test("a flaky record is one line per test", async () => {
  const flaky: Flaky = {
    package: "a",
    program: "a",
    command: "cargo test -p a --lib -- --exact x y",
    tests: names(["x", "y"]),
  };
  const records = flakyRecords("2026-11-28T00:00:00Z", "abc", [flaky]);
  strictEqual(records.length, 2);
  const record: unknown = JSON.parse(records[1] ?? "");
  deepStrictEqual(record, {
    time: "2026-11-28T00:00:00Z",
    commit: "abc",
    package: "a",
    program: "a",
    test: "y",
    command: "cargo test -p a --lib -- --exact x y",
  });
});

/** 時間の長いテストプログラムの一覧は、ログの最後に空行を挟んで足す。 */
await test("the slowest programs close the log", () => {
  const times: ProgramTime[] = [{ command: "cargo test -p a --lib", seconds: 1.5 }];
  strictEqual(
    finishLog("log\n", [], times),
    "log\n\nthe 1 slowest test programs of 1:\n    1.5s  cargo test -p a --lib\n",
  );
});

/** 同時に動かせないテストプログラムと重いテストプログラムの一覧は、載せる名前を持つ。 */
await test("the serial and heavy lists keep their entries", () => {
  deepStrictEqual(SERIAL, [["cardsim-mock-site", "mock_site"]]);
  deepStrictEqual(
    HEAVY.map(([packageName, target]) => `${packageName} ${target}`),
    [
      "cardsim-gui replay",
      "cardsim-probe candidate_observation",
      "cardsim-probe card_id_table_cards",
      "cardsim-probe fuzz",
    ],
  );
});

/** 非同期の例外の文を返す。 */
async function messageOfAsync(operation: () => Promise<unknown>): Promise<string> {
  try {
    await operation();
  } catch (error) {
    return error instanceof Error ? error.message : String(error);
  }
  throw new Error("the operation did not fail");
}
