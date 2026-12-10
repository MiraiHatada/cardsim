// テストプログラムの選び方・流し方・集計。外部のプロセスは起こさず、記録した Cargo の出力を見本にして確かめる（`ward/fixtures/check/`）。
import { deepStrictEqual, ok, strictEqual } from "node:assert";
import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import { type TestBinary, rerunCommand } from "./cargo-messages.ts";
import {
  type DocRun,
  type Heavy,
  type Scope,
  HEAVY,
  SERIAL,
  buildSelection,
  docSelection,
  mergeHeavy,
  packageArgs,
  programArgs,
  runBinaries,
  selectBinaries,
  selectedPackagesFor,
  splitHeavy,
  workspacePrograms,
  workspaceReport,
} from "./runner.ts";
import {
  ALWAYS_FAILS,
  BUILD_GUI,
  BUILD_PACKAGES,
  BUILD_PROGRAM,
  BUILD_WORKSPACE,
  DOC_FAILED,
  DOC_PASSED,
  FIXTURE_ROOT,
  FLAKY_RERUN,
  binaryOf,
  expected,
  messageOfAsync,
  names,
  outcome,
  pairs,
  program,
  recordedGraph,
  select,
} from "./testing.ts";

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
  const binaries = [binaryOf("cardsim-probe", "fuzz"), binaryOf("cardsim-gui-play", "replay")];
  const [skipped] = splitHeavy(binaries, null, { kind: "skip" });
  deepStrictEqual(
    skipped.map((binary) => [binary.package, binary.target]),
    [
      ["cardsim-gui-play", "replay"],
      ["cardsim-probe", "fuzz"],
    ],
  );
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

/** ワークスペース全体を流すときは、パッケージを名指さない。 */
await test("a workspace run names no packages", () => {
  deepStrictEqual(packageArgs(null), ["--workspace"]);
  deepStrictEqual(packageArgs(["cardsim-core"]), ["-p", "cardsim-core"]);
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
      ["cardsim-gui-play", "replay"],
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
      ["cardsim-gui-play", "replay"],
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
      ["cardsim-gui-play", "replay"],
      ["cardsim-probe", "fuzz"],
    ]),
  );
  const docPackages = new Set(["a", "cardsim-gui-play", "cardsim-fetch", "cardsim-probe"]);
  deepStrictEqual(selection.docPackages, docPackages);
  deepStrictEqual(docSelection(null, docPackages), ["--workspace"]);
  deepStrictEqual(docSelection(names(["a"]), new Set(["a"])), ["-p", "a"]);
});

/** 重いテストだけのパッケージで、テストプログラムを1つも流さなくても、doc テストを回す。 */
await test("a doctest gets a temporary directory without running programs", async () => {
  const selection = await select(BUILD_GUI, names(["cardsim-gui-play"]), [], { kind: "skip" });
  deepStrictEqual(selection.running, []);
  deepStrictEqual(pairs(selection.skipped), expected([["cardsim-gui-play", "replay"]]));
  deepStrictEqual(selection.docPackages, new Set(["cardsim-gui-play"]));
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

/** 同時に動かせないテストプログラムと重いテストプログラムの一覧は、載せる名前を持つ。 */
await test("the serial and heavy lists keep their entries", () => {
  deepStrictEqual(SERIAL, [["cardsim-mock-site", "mock_site"]]);
  deepStrictEqual(
    HEAVY.map(([packageName, target]) => `${packageName} ${target}`),
    [
      "cardsim-gui-play replay",
      "cardsim-probe candidate_observation",
      "cardsim-probe card_id_table_cards",
      "cardsim-probe fuzz",
    ],
  );
});
