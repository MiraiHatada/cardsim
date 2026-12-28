// `check` と `fullcheck` の項目の並び・引数・表・見出し・失敗した項目の出し方。
// 外部のプロセスは起こさず、項目の組み立てと純粋な関数だけを確かめる。
import { deepStrictEqual, ok, strictEqual, throws } from "node:assert";
import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import { helpRequested, unknownArgument } from "../../lib/arguments.ts";
import { displayWidth } from "../../lib/width.ts";
import { UsageError } from "../../lib/usage.ts";
import { Graph, KNOWN_ITEMS, plan, type Plan } from "./changed.ts";
import {
  ARGUMENT_NAMES,
  type CheckArguments,
  type PnpmCommand,
  type RunResult,
  applyPlan,
  cleanNames,
  exitCodeOf,
  failureTail,
  flakyLines,
  flakyNote,
  heavyNote,
  heavyScope,
  JOBS_ENV,
  jobsOf,
  parseArguments,
  PNPM_MISSING,
  pnpmCommand,
  programLabels,
  runWard,
  skipReasonOf,
  skippedLines,
  testWhat,
  unknownItemMessage,
  usage,
  wardCommandParts,
  wardItemParts,
  withJobs,
} from "./check.ts";
import { type Item, checkItems } from "./items.ts";
import { formatSeconds, tableLines } from "./table.ts";
import { failedListRange, slowestListStart } from "./libtest.ts";

/** 名前だけの並び。 */
function itemNames(): readonly string[] {
  return checkItems().map((item) => item.name);
}

/** 名前の項目。 */
function itemNamed(name: string): Item {
  const item = checkItems().find((candidate) => candidate.name === name);
  if (item === undefined) {
    throw new Error(`no item ${name}`);
  }
  return item;
}

/** 項目のコマンドの引数。 */
function commandArgs(name: string): readonly string[] {
  const task = itemNamed(name).task;
  return task.kind === "command" ? task.command : [];
}

/** 1パッケージの計画。 */
function packagePlan(packageName: string, commentOnly: readonly string[]): Plan {
  return {
    kind: "items",
    items: [],
    packages: [packageName],
    programs: [],
    commentOnly,
  };
}

/** `crates/core` と `crates/app` の小さなワークスペース（重いテストの範囲の見本）。 */
function coreGraph(): Graph {
  return Graph.fromMetadata("C:\\w", {
    packages: [
      {
        name: "cardsim-core",
        manifest_path: "C:\\w\\crates\\core\\Cargo.toml",
        targets: [{ kind: ["lib"] }],
        dependencies: [],
      },
      {
        name: "cardsim-app",
        manifest_path: "C:\\w\\crates\\app\\Cargo.toml",
        targets: [{ kind: ["lib"] }],
        dependencies: [{ name: "cardsim-core", path: "crates/core" }],
      },
    ],
  });
}

/** 引数が通ったときの値。 */
function okArguments(kind: "check" | "fullcheck", args: readonly string[]): CheckArguments {
  return parseArguments(kind, args);
}

/** 引数の誤りの文。 */
function argumentError(kind: "check" | "fullcheck", args: readonly string[]): string {
  try {
    parseArguments(kind, args);
  } catch (error) {
    if (error instanceof UsageError) {
      return error.message;
    }
    throw error;
  }
  throw new Error("the arguments were accepted");
}

/** 例外の文を返す。 */
async function messageOf(operation: () => Promise<unknown>): Promise<string> {
  try {
    await operation();
  } catch (error) {
    return error instanceof Error ? error.message : String(error);
  }
  throw new Error("the operation did not fail");
}

/** `CARDSIM_WARD_JOBS` だけを持つ環境の写し。`undefined` なら変数が無い。 */
function jobsEnv(value?: string): Readonly<Record<string, string | undefined>> {
  return value === undefined ? {} : { [JOBS_ENV]: value };
}

/** 飛ばす理由は、飛ばした指定を名指す。 */
await test("the skip reasons name the flag that skipped the item", () => {
  const running = { skip: [], buildOnly: false, quick: false };
  strictEqual(skipReasonOf(itemNamed("test"), running), undefined);
  strictEqual(
    skipReasonOf(itemNamed("test"), { skip: ["test"], buildOnly: false, quick: false }),
    "requested with --skip",
  );
  strictEqual(
    skipReasonOf(itemNamed("fmt"), { skip: [], buildOnly: true, quick: false }),
    "--build-only (builds nothing)",
  );
  strictEqual(
    skipReasonOf(itemNamed("clippy"), { skip: [], buildOnly: false, quick: true }),
    "--quick (skips fmt, clippy and clippy-gui)",
  );
  const items = checkItems();
  applyPlan(
    items,
    { kind: "items", items: ["fmt"], packages: [], programs: [], commentOnly: [] },
    "main",
    0,
    [],
  );
  strictEqual(skipReasonOf(itemNamed("test"), running), undefined, "the fresh item runs");
  const planned = items.find((item) => item.name === "test");
  strictEqual(
    skipReasonOf(planned ?? itemNamed("test"), running),
    "--changed: nothing from main touches this",
  );
});

/** 検査の項目を足したら `--changed` の分類にも足す。 */
await test("every check item is known to the changed plan", () => {
  deepStrictEqual(itemNames(), [...KNOWN_ITEMS]);
});

/** 項目に開発のリポジトリだけのものは無く、公開版でも同じ並びで回る。 */
await test("the items are the ones of the public version", () => {
  deepStrictEqual(itemNames(), [
    "fmt",
    "refs",
    "eol",
    "ja-style",
    "crate-deps",
    "crate-graph",
    "data-tests",
    "ward-types",
    "ward-lint",
    "ward-fmt",
    "ward-test",
    "ward-deps",
    "clippy",
    "clippy-gui",
    "gui-control",
    "test",
  ]);
});

/** `ward` のコマンドの項目は、`ward/main.ts` の子のプロセスで回す引数を持つ。What は `pnpm ward …` のまま。 */
await test("the ward command items name their arguments", () => {
  for (const [name, args, what] of [
    ["fmt", ["fmt", "--check"], "pnpm ward fmt --check"],
    ["refs", ["refs"], "pnpm ward refs"],
    ["eol", ["eol"], "pnpm ward eol"],
    ["ja-style", ["ja-style"], "pnpm ward ja-style"],
    ["crate-deps", ["crate-deps"], "pnpm ward crate-deps"],
    ["crate-graph", ["crate-graph", "--check"], "pnpm ward crate-graph --check"],
    ["data-tests", ["data-tests"], "pnpm ward data-tests"],
  ] as const) {
    const item = itemNamed(name);
    deepStrictEqual(item.task.kind === "ward-command" ? item.task.args : undefined, args, name);
    strictEqual(item.what, what, name);
  }
});

/** `ward-` の項目は、型・lint・整形・テスト・依存の検査をそれぞれのコマンドで回す。 */
await test("the ward items name their tasks", () => {
  const tasks = checkItems()
    .filter((item) => item.task.kind === "ward")
    .map((item) => (item.task.kind === "ward" ? `${item.name}:${item.task.task.kind}` : ""));
  deepStrictEqual(tasks, [
    "ward-types:pnpm",
    "ward-lint:pnpm",
    "ward-fmt:pnpm",
    "ward-test:node-test",
    "ward-deps:npm-deps",
  ]);
});

/** 与えたファイルだけがあることにする述語。 */
function fileFinder(files: readonly string[]): (candidate: string) => Promise<boolean> {
  return async (candidate: string) => files.includes(candidate);
}

/** `pnpm` は `npm_execpath` の `.exe`、`.js`/`.cjs`、PATHの `pnpm.exe` の順に決める。 */
await test("the pnpm command comes from npm_execpath or PATH", async () => {
  const base = {
    pathValue: ["C:\\one", "C:\\two"].join(";"),
    nodeExecPath: "C:\\node\\node.exe",
    windows: true,
  };
  // `npm_execpath` が `.exe` ならそれ。
  deepStrictEqual(
    await pnpmCommand({
      ...base,
      npmExecPath: "C:\\pnpm\\pnpm.exe",
      isFile: fileFinder(["C:\\pnpm\\pnpm.exe"]),
    }),
    { program: "C:\\pnpm\\pnpm.exe", prefix: [] },
  );
  // `.js`/`.cjs` なら Node の入口として渡す。
  deepStrictEqual(
    await pnpmCommand({
      ...base,
      npmExecPath: "C:\\pnpm\\pnpm.cjs",
      isFile: fileFinder(["C:\\pnpm\\pnpm.cjs"]),
    }),
    { program: "C:\\node\\node.exe", prefix: ["C:\\pnpm\\pnpm.cjs"] },
  );
  // `npm_execpath` が無ければPATHの `pnpm.exe`。
  deepStrictEqual(
    await pnpmCommand({
      ...base,
      npmExecPath: undefined,
      isFile: fileFinder(["C:\\two\\pnpm.exe"]),
    }),
    { program: "C:\\two\\pnpm.exe", prefix: [] },
  );
  // `.cmd` は Node がシェル無しで起こせないので、PATHの `.exe` を探す。
  deepStrictEqual(
    await pnpmCommand({
      ...base,
      npmExecPath: "C:\\pnpm\\pnpm.cmd",
      isFile: fileFinder(["C:\\pnpm\\pnpm.cmd", "C:\\two\\pnpm.exe"]),
    }),
    { program: "C:\\two\\pnpm.exe", prefix: [] },
  );
  // 見つからなければ、`pnpm ward check` から起こすよう案内する（`pnpm.cmd` しか無いときもここへ来る）。
  const message = await messageOf(async () =>
    pnpmCommand({ ...base, npmExecPath: undefined, isFile: fileFinder([]) }),
  );
  strictEqual(message, PNPM_MISSING);
  ok(message.includes("pnpm ward check"), message);
});

/** `ward` のコマンドと `ward-` の項目は、プログラム・引数・作業ディレクトリを組み立てる。 */
await test("the ward items are built from their parts", () => {
  const root = "C:\\repo";
  const node = "C:\\node\\node.exe";
  const pnpm: PnpmCommand = { program: "C:\\pnpm\\pnpm.exe", prefix: [] };
  deepStrictEqual(wardCommandParts(root, ["refs"], node), {
    program: node,
    args: [join(root, "ward", "main.ts"), "refs"],
    cwd: root,
  });
  deepStrictEqual(wardItemParts(root, { kind: "node-test" }, undefined, node), {
    program: "node",
    args: ["--test", "ward"],
    cwd: root,
  });
  deepStrictEqual(wardItemParts(root, { kind: "npm-deps" }, pnpm, node), {
    program: node,
    args: [join(root, "ward", "main.ts"), "npm-deps"],
    cwd: root,
  });
  deepStrictEqual(
    wardItemParts(
      root,
      { kind: "pnpm", args: ["exec", "tsc", "--noEmit", "-p", "ward"] },
      pnpm,
      node,
    ),
    {
      program: "C:\\pnpm\\pnpm.exe",
      args: ["--silent", "exec", "tsc", "--noEmit", "-p", "ward"],
      cwd: root,
    },
  );
  // `.cjs` の pnpm は Node の入口として渡す。
  deepStrictEqual(
    wardItemParts(
      root,
      { kind: "pnpm", args: ["exec", "biome", "check", "ward"] },
      { program: node, prefix: ["C:\\pnpm\\pnpm.cjs"] },
      node,
    ),
    {
      program: node,
      args: ["C:\\pnpm\\pnpm.cjs", "--silent", "exec", "biome", "check", "ward"],
      cwd: root,
    },
  );
});

/** `--build-only` は clippy の2つとテストのビルドと `gui-control` のビルドだけを回す。 */
await test("the build only run builds clippy the tests and gui control only", () => {
  deepStrictEqual(
    checkItems()
      .filter((item) => item.build !== "skip")
      .map((item) => [item.name, item.build]),
    [
      ["clippy", "same"],
      ["clippy-gui", "same"],
      ["gui-control", "no-run"],
      ["test", "same"],
    ],
  );
});

/** `clippy-gui` と `gui-control` は `clippy`・`test` と同じ `--workspace` で打つ。 */
await test("the gui items use the workspace feature set", () => {
  deepStrictEqual(commandArgs("clippy-gui"), [
    "cargo",
    "clippy",
    "--workspace",
    "--all-targets",
    "--features",
    "cardsim-gui/control",
    "--",
    "-D",
    "warnings",
  ]);
  deepStrictEqual(commandArgs("gui-control"), [
    "cargo",
    "test",
    "--workspace",
    "--features",
    "cardsim-gui/control",
    "--lib",
    "--test",
    "window",
    "--test",
    "control",
  ]);
});

/** `node_modules` が無ければ、`ward-` の項目は依存を入れる1行で落ちる。 */
await test("ward items fail with the install line when node_modules is missing", async () => {
  const root = await mkdtemp(join(tmpdir(), "ward-check-items-"));
  try {
    const result: RunResult = await runWard(root, {
      kind: "pnpm",
      args: ["exec", "tsc", "--noEmit", "-p", "ward"],
    });
    strictEqual(result.code, 1);
    ok(result.log.toString("utf8").includes("pnpm install --frozen-lockfile"), "the install line");
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

/** `--changed` がコメントだけと見たファイルを、見出しにファイル名つきで出す。 */
await test("a comment only plan names the files in the header", () => {
  const items = checkItems();
  const commentOnly = ["crates/core/src/state.rs"];
  const planValue: Plan = {
    kind: "items",
    items: ["doc", "fmt", "refs"],
    packages: [],
    programs: [],
    commentOnly,
  };
  const lines = applyPlan(items, planValue, "main", 1, commentOnly);
  ok(lines.includes("comment-only (not counted for tests):"));
  ok(lines.includes(`  ${commentOnly[0] ?? ""}`));
  const testItem = items.find((item) => item.name === "test");
  ok((testItem?.skipReason ?? "") !== "");
});

/** 分からないファイルで全項目を回すときも、見出しにコメントだけと見たファイルを出す。 */
await test("an everything plan names the comment only files in the header", () => {
  const items = checkItems();
  const commentOnly = ["crates/core/src/state.rs"];
  const planValue: Plan = { kind: "everything", reason: "somewhere/new.rs is not classified" };
  const lines = applyPlan(items, planValue, "main", 2, commentOnly);
  ok(lines.at(0)?.includes("everything runs") === true, lines.join("\n"));
  ok(lines.includes("comment-only (not counted for tests):"));
  ok(lines.includes(`  ${commentOnly[0] ?? ""}`));
});

/** `--changed` がテストプログラム1本だけを選んだら、表の `test` の行と見出しにその名前を出す。 */
await test("a changed program plan names the test program", () => {
  const items = checkItems();
  const planValue: Plan = {
    kind: "items",
    items: ["refs", "test"],
    packages: [],
    programs: [{ package: "cardsim-raw", target: "fetched_official_fingerprints" }],
    commentOnly: [],
  };
  const lines = applyPlan(items, planValue, "main", 1, []);
  const label = "cargo test -p cardsim-raw --test fetched_official_fingerprints";
  ok(lines.join("\n").includes(label));
  const testItem = items.find((item) => item.name === "test");
  ok((testItem?.what ?? "").includes(label), testItem?.what);
  const task = testItem?.task;
  ok(
    task?.kind === "tests" &&
      task.scope.kind === "selected" &&
      task.scope.packages.length === 1 &&
      task.scope.packages[0] === "cardsim-raw" &&
      task.scope.programs.at(0)?.target === "fetched_official_fingerprints",
    "the test item runs the program",
  );
});

/** 重いテストの範囲は、変わったパッケージ。ルールを実装するディレクトリか、分からないファイルなら全部。 */
await test("the heavy scope follows the changed packages and the rules", () => {
  const graph = coreGraph();
  deepStrictEqual(heavyScope(packagePlan("cardsim-app", []), [], graph), {
    kind: "packages",
    packages: new Set(["cardsim-app"]),
  });
  deepStrictEqual(heavyScope(packagePlan("cardsim-app", []), ["crates/core/src/state.rs"], graph), {
    kind: "run",
  });
  deepStrictEqual(
    heavyScope(
      packagePlan("cardsim-app", ["crates/core/src/state.rs"]),
      ["crates/core/src/state.rs"],
      graph,
    ),
    { kind: "packages", packages: new Set(["cardsim-app"]) },
  );
  deepStrictEqual(heavyScope({ kind: "everything", reason: "somewhere/new.rs" }, [], graph), {
    kind: "run",
  });
});

/** crate の READMEだけの変更は、ルールを実装するディレクトリの下でも重いテストを全部にしない。 */
await test("a crate readme does not widen the heavy scope", () => {
  const graph = coreGraph();
  const readme = ["crates/core/README.md"];
  deepStrictEqual(heavyScope(plan(readme, [], graph, []), readme, graph), {
    kind: "packages",
    packages: new Set(),
  });
  const code = ["crates/core/src/state.rs"];
  deepStrictEqual(heavyScope(plan(code, [], graph, []), code, graph), { kind: "run" });
});

/** 飛ばした項目と揺れは、見出しの下に1項目1行で出す。 */
await test("the heavy and flaky notes count their programs", () => {
  strictEqual(heavyNote(3), "3 heavy test programs skipped (fullcheck runs them)");
  strictEqual(heavyNote(0), undefined);
  strictEqual(flakyNote(2), "2 flaky tests passed on the rerun");
  strictEqual(flakyNote(0), undefined);
  deepStrictEqual(
    flakyLines([
      { package: "a", program: "a", command: "cargo test -p a --lib", tests: ["x", "y"] },
      { package: "b", program: "b", command: "cargo test -p b --lib", tests: ["z"] },
    ]),
    ["!! flaky:", "  a a (x, y)", "  b b (z)"],
  );
  deepStrictEqual(flakyLines([]), []);
  deepStrictEqual(
    skippedLines([
      { name: "fmt", what: "cargo fmt", result: "skipped", seconds: 0, reason: "--quick" },
      { name: "test", what: "tests", result: "passed", seconds: 1, reason: "" },
      { name: "clippy", what: "cargo clippy", result: "skipped", seconds: 0, reason: "--skip" },
    ]),
    ["!! skipped:", "  fmt (--quick)", "  clippy (--skip)"],
  );
  deepStrictEqual(skippedLines([]), []);
});

/** 表の `test` の行の文。 */
await test("the test item describes the programs it runs", () => {
  strictEqual(testWhat([], []), "no test programs");
  strictEqual(testWhat(["a"], []), "the test programs of a");
  strictEqual(
    testWhat([], [{ package: "cardsim-raw", target: "fetched_official_fingerprints" }]),
    "the test programs: cargo test -p cardsim-raw --test fetched_official_fingerprints",
  );
  strictEqual(
    programLabels([
      { package: "a", target: "one" },
      { package: "b", target: "two" },
    ]),
    "cargo test -p a --test one, cargo test -p b --test two",
  );
});

/** 秒は小数1桁で、整数部分を3桁ごとに区切る。 */
await test("seconds keep one decimal and group thousands", () => {
  strictEqual(formatSeconds(0), "0.0");
  strictEqual(formatSeconds(1.04), "1.0");
  strictEqual(formatSeconds(23.55), "23.6");
  strictEqual(formatSeconds(184.2), "184.2");
  strictEqual(formatSeconds(1234.5), "1,234.5");
});

/** 表は表示の幅で桁をそろえる。 */
await test("the table pads by display width", () => {
  strictEqual(displayWidth("abc"), 3);
  strictEqual(displayWidth("日本語"), 6);
  const lines = tableLines([
    {
      name: "fmt",
      what: "cargo fmt --all --check",
      result: "passed",
      seconds: 1,
      reason: "",
    },
  ]);
  strictEqual(lines.length, 3);
  strictEqual(lines[1], "----  -----------------------  ------  -------  -----------");
  strictEqual(lines[2], "fmt   cargo fmt --all --check  passed      1.0");
});

/** 一覧の後の長い出力と遅いテストの一覧が最後に来ても、落ちた一覧を表示する。 */
await test("the test tail keeps the failed list before the slowest list", () => {
  const lines: string[] = Array.from({ length: 50 }, (_, index) => `    early output ${index}`);
  lines.push("error: 1 targets failed:");
  lines.push("    cargo test -p a --lib");
  lines.push(...Array.from({ length: 40 }, (_, index) => `    later output ${index}`));
  lines.push("the 1 slowest test programs of 4:");
  lines.push("   12.0s  cargo test -p a --lib");
  // ログの最後の30行には落ちた一覧が入らない。
  ok(!lines.slice(lines.length - 30).some((line) => line.startsWith("error: ")));
  const tail = failureTail(lines, 30, "test");
  ok(
    tail.some((line) => line === "error: 1 targets failed:"),
    tail.join("\n"),
  );
  ok(tail.some((line) => line === "    cargo test -p a --lib"));
  ok(!tail.some((line) => line.includes("slowest")));
  // `test` 以外の項目は最後の30行のまま。
  const other = failureTail(lines, 30, "clippy");
  ok(other.some((line) => line.includes("slowest")));
});

/** 標準エラーのビルドの行が後ろに長く続いても、落ちたテストの名前と panic の文を出す。 */
await test("the tail keeps the failed tests before a long build output", () => {
  const section = [
    "failures:",
    "",
    "---- a_window_opens stdout ----",
    "thread 'a_window_opens' panicked at crates/gui/tests/window.rs:1:1:",
    "the window is closed",
    "",
    "failures:",
    "    a_window_opens",
    "",
    "test result: FAILED. 1 passed; 1 failed; 0 ignored",
  ];
  const lines = [
    "running 2 tests",
    "test a_window_closes ... ok",
    ...section,
    ...Array.from({ length: 40 }, (_, index) => `   Compiling crate-${index} v0.1.0`),
    "error: test failed, to rerun pass `--test window`",
  ];
  const expected = [...section, ...lines.slice(-30)];
  deepStrictEqual(failureTail(lines, 30, "gui-control"), expected);
  deepStrictEqual(failureTail(lines, 30, "test"), expected);
  // 区画が最後の行に重なっても、同じ行を2度出さない。
  deepStrictEqual(failureTail(lines.slice(0, 20), 30, "gui-control"), lines.slice(0, 20));
});

/** 一覧と遅い一覧の見出しが離れていても、その間の通った出力は出さない。 */
await test("the test tail does not print the gap after the failed list", () => {
  const lines: string[] = Array.from({ length: 10 }, (_, index) => `    early output ${index}`);
  lines.push("error: 2 targets failed:");
  lines.push("    cargo test -p a --lib");
  lines.push("    cargo test -p b --test two");
  lines.push(...Array.from({ length: 1000 }, (_, index) => `    passing output ${index}`));
  lines.push("the 3 slowest test programs of 4:");
  lines.push("   12.0s  cargo test -p a --lib");
  const tail = failureTail(lines, 30, "test");
  // 一覧の3行と、遅い一覧の手前の最後の30行だけ。
  ok(tail.length <= 3 + 30, `${tail.length} lines`);
  for (const line of [
    "error: 2 targets failed:",
    "    cargo test -p a --lib",
    "    cargo test -p b --test two",
    "    passing output 999",
  ]) {
    ok(
      tail.some((element) => element === line),
      line,
    );
  }
  ok(!tail.some((line) => line.includes("slowest")));
  ok(!tail.some((line) => line === "    passing output 0"));
  deepStrictEqual(failedListRange(lines), {
    start: 10,
    end: 13,
  });
  strictEqual(slowestListStart(lines), lines.length - 2);
});

/** `--only`・`--skip` の値はカンマで切り、前後の空白を落とす。 */
await test("names are split on commas", () => {
  strictEqual(cleanNames(okArguments("check", ["--only", "fmt, test"]).only).join(","), "fmt,test");
  deepStrictEqual(cleanNames(okArguments("check", ["--only", ""]).only), []);
  deepStrictEqual(cleanNames(okArguments("check", ["--only", " fmt , ,test "]).only), [
    "fmt",
    "test",
  ]);
  deepStrictEqual(cleanNames(okArguments("check", ["--only", "fmt", "--only", "test"]).only), [
    "fmt",
    "test",
  ]);
});

/** `--only`・`--skip` の名前が項目に無ければ、その名前と項目の一覧を出す。 */
await test("an unknown check item is named with the items", () => {
  const names = ["fmt", "test"];
  strictEqual(
    unknownItemMessage(names, ["no-such-item"], []),
    "unknown item: no-such-item\nitems: fmt, test",
  );
  strictEqual(unknownItemMessage(names, ["test"], ["fmx"]), "unknown item: fmx\nitems: fmt, test");
  strictEqual(unknownItemMessage(names, ["test"], ["fmt"]), undefined);
  strictEqual(unknownItemMessage(names, [], []), undefined);
});

/** `--help` は引数の説明を出して0で終わる。 */
await test("the help lists the options", () => {
  for (const kind of ["check", "fullcheck"] as const) {
    const message = usage(kind);
    ok(message.startsWith(`usage: pnpm ward ${kind}`), message);
    ok(message.includes("--only"), message);
  }
});

/** `--changed` は値を取っても取らなくてもよい。 */
await test("the changed base is optional", () => {
  deepStrictEqual(okArguments("check", ["--changed"]).changed, { base: null });
  deepStrictEqual(okArguments("check", ["--changed", "main"]).changed, { base: "main" });
  deepStrictEqual(okArguments("check", ["--changed=origin/main"]).changed, {
    base: "origin/main",
  });
  const withQuick = okArguments("check", ["--changed", "--quick"]);
  deepStrictEqual(withQuick.changed, { base: null });
  strictEqual(withQuick.quick, true);
});

/** `--changed` と `--heavy-since` は2回書けない（引数の誤りで終了2）。 */
await test("a base written twice is an error", () => {
  ok(argumentError("check", ["--changed", "main", "--changed"]).includes("--changed"));
  ok(argumentError("check", ["--changed=main", "--changed=next"]).includes("--changed"));
  ok(
    argumentError("check", ["--heavy-since", "main", "--heavy-since", "next"]).includes(
      "--heavy-since",
    ),
  );
  ok(
    argumentError("check", ["--heavy-since=main", "--heavy-since=next"]).includes("--heavy-since"),
  );
  // 別の引数なら2回書ける。
  const parsed = okArguments("check", ["--changed", "main", "--heavy-since", "next"]);
  deepStrictEqual(parsed.changed, { base: "main" });
  strictEqual(parsed.heavySince, "next");
});

/** `-j` は正の整数だけを取る。 */
await test("the job count is a positive number", () => {
  strictEqual(okArguments("check", ["-j", "2"]).jobs, 2);
  strictEqual(okArguments("check", ["-j", "16"]).jobs, 16);
  strictEqual(okArguments("check", ["--j", "2"]).jobs, 2);
  ok(argumentError("check", ["-j", "0"]).includes("-j"));
  ok(argumentError("check", ["-j", "x"]).includes("-j"));
  ok(argumentError("check", ["-j"]).includes("-j"));
});

/** `--j` は `-j` と同じ引数で、知らない引数にしない。 */
await test("the long job flag is known", () => {
  strictEqual(unknownArgument(["--j", "2"], ARGUMENT_NAMES), undefined);
  strictEqual(helpRequested(["--j", "2"], ARGUMENT_NAMES), false);
  strictEqual(helpRequested(["-j", "2", "--help"], ARGUMENT_NAMES), true);
});

/** `-j` が無ければ `CARDSIM_WARD_JOBS`、それも無ければ並列度。`-j` が勝ち、不正な値はエラー。 */
await test("the job default comes from the environment or the parallelism", () => {
  strictEqual(jobsOf(undefined, jobsEnv(), 12), 12);
  strictEqual(jobsOf(undefined, jobsEnv("3"), 12), 3);
  strictEqual(jobsOf(4, jobsEnv("3"), 12), 4);
  for (const bad of ["", "0", "-1", "x", "1.5", " 3"]) {
    throws(() => jobsOf(undefined, jobsEnv(bad), 12), UsageError, bad);
  }
});

/** 知らない引数と、`fullcheck` が取らない引数は誤り。 */
await test("unknown arguments are errors", () => {
  ok(argumentError("check", ["--nope"]).includes("--nope"));
  ok(argumentError("check", ["stray"]).includes("stray"));
  ok(argumentError("fullcheck", ["--heavy-since", "main"]).includes("--heavy-since"));
  ok(argumentError("fullcheck", ["--build-only"]).includes("--build-only"));
});

/** `cargo` のビルドの項目にだけ `-j` を足す（`fmt` には足さない）。 */
await test("the job count goes to the cargo builds", () => {
  deepStrictEqual(withJobs(["cargo", "clippy", "--workspace"], true, 4), [
    "cargo",
    "clippy",
    "-j",
    "4",
    "--workspace",
  ]);
  deepStrictEqual(withJobs(["cargo", "fmt", "--all", "--check"], false, 4), [
    "cargo",
    "fmt",
    "--all",
    "--check",
  ]);
  deepStrictEqual(withJobs(["node", "--test", "ward"], true, 4), ["node", "--test", "ward"]);
});

/** 落ちた項目が1つでもあれば終了コード1。 */
await test("a failed row makes the exit code one", () => {
  strictEqual(exitCodeOf([{ result: "passed" }, { result: "skipped" }]), 0);
  strictEqual(exitCodeOf([{ result: "passed" }, { result: "failed" }]), 1);
});
