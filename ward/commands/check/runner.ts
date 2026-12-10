// テストプログラムを同時に流す。`cargo test` はテストプログラムを1つずつ順に実行するので、数が増えるほど待ち時間が伸びる。
// ビルドは Cargo に任せ、できた実行ファイルを同時に実行する。
// 落ちたプログラムは libtest の `failures:` の名前だけを `--exact` で回し直し、その数だけ通ったときだけ揺れとして `out/check-all/flaky.jsonl` に残す。
import { mkdir } from "node:fs/promises";

import { describeError } from "../../lib/json.ts";
import { compareCodePoints } from "../../lib/order.ts";
import { type ProcessResult, runProcess } from "../../lib/process.ts";
import {
  type TestBinary,
  linkedDirs,
  parseBinaries,
  rerunCommand,
  tempRoot,
  testCommandParts,
} from "./cargo-messages.ts";
import { Graph, type Program, comparePrograms } from "./changed.ts";
import {
  type Flaky,
  type Outcome,
  type ProgramTime,
  applyRerun,
  appendFlakyRecords,
  finishLog,
  passedCount,
  testsToRerun,
} from "./libtest.ts";

/** 同時に動かすと壊れるテストプログラム（パッケージ, ターゲット）。ほかが終わってから順に流す。 */
// `mock_site` は応答までの実時間を測るので、負荷の下では外れる。
export const SERIAL: readonly (readonly [string, string])[] = [["cardsim-mock-site", "mock_site"]];

/**
 * 重いテストプログラム（パッケージ, ターゲット）。`check` は既定で飛ばし、`fullcheck` が流す。
 * 単独で10秒を超え、確かめる中身を減らせないものを載せる。対局を何局も回すテストは、単独では10秒未満でもほかのテストと並ぶと時間がかかるので載せる。
 * 各行のコメントに、何局回すか・単独で何秒かを書く。
 */
export const HEAVY: readonly (readonly [string, string])[] = [
  // 伏せた手札の対局を指す。単独で約10秒。
  ["cardsim-gui-play", "replay"],
  // 2つの seed で大会の全デッキ・全手の候補の観測を作り、付与・喪失の300局も回す。単独で約15秒。
  ["cardsim-probe", "candidate_observation"],
  // カードIDテーブルのカードで50局を全コアで回す。単独で約7秒。
  ["cardsim-probe", "card_id_table_cards"],
  // ランダムなデッキ100局とMCTS 4局を回す。単独で約7秒。
  ["cardsim-probe", "fuzz"],
];

/** 一覧の重いテストプログラムを流す範囲。 */
export type Heavy =
  | { readonly kind: "skip" }
  | { readonly kind: "run" }
  | { readonly kind: "packages"; readonly packages: ReadonlySet<string> };

/** `test` の項目が流すテストの範囲。 */
export type Scope =
  | { readonly kind: "workspace" }
  | {
      /** 流すパッケージ。 */
      readonly kind: "selected";
      readonly packages: readonly string[];
      /** テストプログラムのパッケージでは、名指したプログラムだけを流す。空なら `packages` のテストすべて。 */
      readonly programs: readonly Program[];
    };

/** `test` の項目の結果。 */
export interface TestRun {
  readonly code: number;
  readonly log: Buffer;
  /** 一覧にあって流さなかったテストプログラムの数。 */
  readonly skipped: number;
  /** 回し直しで通ったテスト（揺れ）。 */
  readonly flaky: readonly Flaky[];
}

/** ワークスペース1つを回した結果。 */
export interface WorkspaceRun {
  readonly code: number;
  log: Buffer;
  readonly times: readonly ProgramTime[];
  readonly skipped: number;
  readonly flaky: readonly Flaky[];
}

/** ワークスペースのテストのビルドから選んだ、流すものと飛ばすもの。 */
export interface Selection {
  /** 流すテストプログラム。 */
  readonly running: readonly TestBinary[];
  /** 流さない重いテストプログラム。 */
  readonly skipped: readonly TestBinary[];
  /** doc テストを回すパッケージ。 */
  readonly docPackages: ReadonlySet<string>;
  /** テストプログラムと doc テストの一時ディレクトリ。テストプログラムが1つもビルドされなければ `undefined`。 */
  readonly temp: string | undefined;
  /** ビルドスクリプトが指定したリンク先。 */
  readonly linked: readonly string[];
}

/** doc テストの結果。 */
export interface DocRun {
  readonly stdout: string;
  readonly stderr: string;
  readonly success: boolean;
}

/** テストプログラムの (パッケージ, ターゲット) が一覧にあるか。 */
function listedIn(list: readonly (readonly [string, string])[], binary: TestBinary): boolean {
  return list.some(
    ([packageName, target]) => packageName === binary.package && target === binary.target,
  );
}

/** 同時に動かすと壊れるテストプログラムか。 */
function isSerial(binary: TestBinary): boolean {
  return listedIn(SERIAL, binary);
}

/** 重い一覧のテストプログラムか。 */
function isHeavy(binary: TestBinary): boolean {
  return listedIn(HEAVY, binary);
}

/** 2つの範囲を合わせる。どちらかが全部なら全部、そうでなければパッケージの和。 */
export function mergeHeavy(first: Heavy, second: Heavy): Heavy {
  if (first.kind === "run" || second.kind === "run") {
    return { kind: "run" };
  }
  if (first.kind === "skip") {
    return second;
  }
  if (second.kind === "skip") {
    return first;
  }
  return { kind: "packages", packages: new Set([...first.packages, ...second.packages]) };
}

/** `heavy` が `packageName` の重いテストプログラムを流すか。 */
function includesHeavy(heavy: Heavy, packageName: string): boolean {
  if (heavy.kind === "skip") {
    return false;
  }
  if (heavy.kind === "run") {
    return true;
  }
  return heavy.packages.has(packageName);
}

/** テストをビルドし、同時に回し、終了コードとログを返す。 */
export async function runTests(
  root: string,
  scope: Scope,
  heavy: Heavy,
  jobs: number,
): Promise<TestRun> {
  try {
    return await runInner(root, scope, heavy, jobs);
  } catch (error) {
    return {
      code: 1,
      log: Buffer.from(`exception: ${describeError(error)}\n`),
      skipped: 0,
      flaky: [],
    };
  }
}

/** テストを流さずにビルドだけする（`check --build-only`）。選び方とビルドのコマンドは `runTests` と共通。 */
export async function buildTests(
  root: string,
  scope: Scope,
  heavy: Heavy,
  jobs: number,
): Promise<TestRun> {
  try {
    const graph = await Graph.load(root);
    const selected = selectedPackagesFor(graph, scope);
    if (selected !== null && selected.length === 0 && heavy.kind !== "run") {
      return { code: 0, log: Buffer.from(""), skipped: 0, flaky: [] };
    }
    const programs = workspacePrograms(scope, selected);
    let result: ProcessResult;
    try {
      result = await runProcess("cargo", buildArgs(selected, programs, heavy, jobs), root, {
        env: { CARGO_TERM_COLOR: "never" },
      });
    } catch (error) {
      throw new Error(`cannot run cargo: ${describeError(error)}`, { cause: error });
    }
    return { code: result.code, log: result.stderr, skipped: 0, flaky: [] };
  } catch (error) {
    return {
      code: 1,
      log: Buffer.from(`exception: ${describeError(error)}\n`),
      skipped: 0,
      flaky: [],
    };
  }
}

/** テストプログラムをビルドする `cargo test --no-run --message-format=json` の引数。 */
function buildArgs(
  packages: readonly string[] | null,
  programs: readonly Program[],
  heavy: Heavy,
  jobs: number,
): readonly string[] {
  return [
    "test",
    "-j",
    jobs.toString(),
    "--no-run",
    "--message-format=json",
    ...buildSelection(packages, programs, heavy),
  ];
}

/** 選ぶパッケージ。名指したテストプログラムのパッケージも含める。 */
function scopePackages(scope: Scope): readonly string[] | null {
  if (scope.kind === "workspace") {
    return null;
  }
  const selected = new Set<string>(scope.packages);
  for (const program of scope.programs) {
    selected.add(program.package);
  }
  return [...selected].toSorted(compareCodePoints);
}

async function runInner(root: string, scope: Scope, heavy: Heavy, jobs: number): Promise<TestRun> {
  const graph = await Graph.load(root);
  const selected = selectedPackagesFor(graph, scope);
  // 名指したパッケージが無く、重いテストもすべては流さないなら、何もビルドしない。
  if (selected !== null && selected.length === 0 && heavy.kind !== "run") {
    return { code: 0, log: Buffer.from(""), skipped: 0, flaky: [] };
  }
  // テストの実行ファイルは `cargo` の子ではないが、入口が `process.env` に足した `[env]` は `testCommandParts` が写して渡す。
  const run = await runWorkspace(root, graph, selected, scope, heavy, jobs);
  if (run.flaky.length > 0) {
    try {
      await appendFlakyRecords(root, run.flaky);
    } catch (error) {
      run.log = Buffer.concat([
        run.log,
        Buffer.from(`\nwarning: cannot write the flaky records: ${describeError(error)}\n`),
      ]);
    }
  }
  const log = finishLog(run.log.toString("utf8"), run.flaky, run.times);
  return {
    code: run.code,
    log: Buffer.from(log),
    skipped: run.skipped,
    flaky: run.flaky,
  };
}

/** 名指して流すパッケージ。`null` ならワークスペースすべてを流す。 */
export function selectedPackagesFor(graph: Graph, scope: Scope): readonly string[] | null {
  const packages = scopePackages(scope);
  if (packages === null) {
    return null;
  }
  return graph.selectedPackages(packages);
}

/** 対象のワークスペースでビルド、実行、doc テスト、集計を回す。 */
async function runWorkspace(
  root: string,
  graph: Graph,
  packages: readonly string[] | null,
  scope: Scope,
  heavy: Heavy,
  jobs: number,
): Promise<WorkspaceRun> {
  const programs = workspacePrograms(scope, packages);
  let build: ProcessResult;
  try {
    build = await runProcess("cargo", buildArgs(packages, programs, heavy, jobs), root, {
      env: { CARGO_TERM_COLOR: "never" },
    });
  } catch (error) {
    throw new Error(`cannot run cargo: ${describeError(error)}`, { cause: error });
  }
  const buildLog = build.stderr.toString("utf8");
  if (build.code !== 0) {
    return { code: build.code, log: Buffer.from(buildLog), times: [], skipped: 0, flaky: [] };
  }
  const selection = selectBinaries(build.stdout.toString("utf8"), graph, packages, programs, heavy);
  const outcomes = await runBinaries(selection.running, selection.linked, jobs);
  const sorted = outcomes.toSorted((a, b) => comparePrograms(a.binary, b.binary));
  const flaky = await rerunFailed(sorted, selection.linked);
  const doc =
    selection.docPackages.size === 0
      ? undefined
      : await runDoc(root, packages, selection.docPackages, selection.temp, jobs);
  return workspaceReport(buildLog, sorted, doc, selection.skipped, flaky);
}

/** doc テストを回す。 */
async function runDoc(
  root: string,
  packages: readonly string[] | null,
  docPackages: ReadonlySet<string>,
  temp: string | undefined,
  jobs: number,
): Promise<DocRun> {
  const env: Record<string, string> = { CARGO_TERM_COLOR: "never" };
  // `rustdoc` も一時の実行ファイルを作るので、テストプログラムと同じ一時ディレクトリを渡す。
  // 重いテストを飛ばすとテストプログラムを実行していないので、一時ディレクトリが無いことがある。
  if (temp !== undefined) {
    try {
      await mkdir(temp, { recursive: true });
    } catch (error) {
      throw new Error(`cannot create the temporary directory ${temp}: ${describeError(error)}`, {
        cause: error,
      });
    }
    env["TEMP"] = temp;
    env["TMP"] = temp;
  }
  const args = [
    "test",
    "--doc",
    "--no-fail-fast",
    "-j",
    jobs.toString(),
    ...docSelection(packages, docPackages),
  ];
  let result: ProcessResult;
  try {
    result = await runProcess("cargo", args, root, { env });
  } catch (error) {
    throw new Error(`cannot run cargo: ${describeError(error)}`, { cause: error });
  }
  return {
    stdout: result.stdout.toString("utf8"),
    stderr: result.stderr.toString("utf8"),
    success: result.code === 0,
  };
}

/** このワークスペースで名指されているテストプログラム。 */
export function workspacePrograms(
  scope: Scope,
  packages: readonly string[] | null,
): readonly Program[] {
  if (scope.kind === "workspace") {
    return [];
  }
  return scope.programs.filter(
    (program) => packages === null || packages.includes(program.package),
  );
}

/** ワークスペースのテストをビルドする `cargo test` の、パッケージとターゲットを選ぶ引数。 */
export function buildSelection(
  packages: readonly string[] | null,
  programs: readonly Program[],
  heavy: Heavy,
): readonly string[] {
  // 重いテストをすべて流すときは、選んだパッケージの外の重いテストもビルドする。
  const allHeavy = heavy.kind === "run" && packages !== null;
  // 名指したプログラムだけをビルドするのは、このワークスペースで選んだパッケージがどれも名指したプログラムのもので、重いテストをすべては流さないときだけ。
  // すべて流すときは重い一覧のためにワークスペース全体をビルドし、名指したプログラムは `selectBinaries` で絞る。
  const onlyPrograms =
    heavy.kind !== "run" &&
    programs.length > 0 &&
    packages !== null &&
    packages.every((packageName) => programs.some((program) => program.package === packageName));
  if (onlyPrograms) {
    return programArgs(programs);
  }
  if (allHeavy) {
    return ["--workspace"];
  }
  return packageArgs(packages);
}

/** `cargo test --no-run --message-format=json` の出力から、流すテストプログラムと飛ばす重いもの、doc テストを回すパッケージを選ぶ。 */
export function selectBinaries(
  messages: string,
  graph: Graph,
  packages: readonly string[] | null,
  programs: readonly Program[],
  heavy: Heavy,
): Selection {
  let binaries = parseBinaries(messages, graph);
  if (programs.length > 0) {
    for (const program of programs) {
      const built = binaries.some(
        (binary) => binary.package === program.package && binary.target === program.target,
      );
      if (!built) {
        throw new Error(`the test program ${program.package} ${program.target} was not built`);
      }
    }
    binaries = binaries.filter(
      (binary) =>
        // 名指したプログラムのパッケージは、そのプログラムと重い一覧のテストだけを残す。
        // 重い一覧のテストは `splitHeavy` に渡し、流すか飛ばすかを任せる。同じワークスペースのほかのパッケージはそのまま残す。
        !programs.some((program) => program.package === binary.package) ||
        isHeavy(binary) ||
        programs.some(
          (program) => binary.package === program.package && binary.target === program.target,
        ),
    );
  }
  const selected = packages === null ? null : new Set(packages);
  // doc テストは Cargo が1つずつ順に回す。ライブラリの無いパッケージを `-p` で名指すと Cargo が断る。
  // 名指したテストプログラムのパッケージは、そのプログラム1本だけを流すので doc テストも回さない。
  const docPackages = new Set<string>();
  for (const binary of binaries) {
    if (!graph.hasLibrary(binary.package)) {
      continue;
    }
    if (programs.some((program) => program.package === binary.package)) {
      continue;
    }
    if (selected !== null && !selected.has(binary.package)) {
      continue;
    }
    docPackages.add(binary.package);
  }
  const first = binaries[0];
  const temp = first === undefined ? undefined : tempRoot(first);
  // 名指したテストプログラムは、重い一覧の扱いによらず流す。ほかのテストは重い一覧に従う。
  const narrowed = binaries.filter((binary) =>
    programs.some(
      (program) => binary.package === program.package && binary.target === program.target,
    ),
  );
  const ordinary = binaries.filter(
    (binary) =>
      !programs.some(
        (program) => binary.package === program.package && binary.target === program.target,
      ),
  );
  const [skipped, running] = splitHeavy(ordinary, selected, heavy);
  running.push(...narrowed);
  return {
    running,
    skipped,
    docPackages,
    temp,
    linked: linkedDirs(messages),
  };
}

/** doc テストを回す `cargo test --doc` のパッケージを選ぶ引数。 */
export function docSelection(
  packages: readonly string[] | null,
  docPackages: ReadonlySet<string>,
): readonly string[] {
  if (packages === null) {
    return ["--workspace"];
  }
  return [...docPackages].toSorted(compareCodePoints).flatMap((packageName) => ["-p", packageName]);
}

/** ワークスペースの結果とログを作る。 */
export function workspaceReport(
  buildLog: string,
  outcomes: readonly Outcome[],
  doc: DocRun | undefined,
  skipped: readonly TestBinary[],
  flaky: readonly Flaky[],
): WorkspaceRun {
  let log = buildLog;
  for (const outcome of outcomes) {
    log += `\n     Running ${outcome.binary.target} (${outcome.binary.package})\n${outcome.output}`;
  }
  const failed: string[] = outcomes
    .filter((outcome) => !outcome.passed)
    .map((outcome) => rerunCommand(outcome.binary));
  let docPassed = 0;
  if (doc !== undefined) {
    docPassed = passedCount(doc.stdout);
    log += doc.stdout;
    log += doc.stderr;
    if (!doc.success) {
      failed.push("cargo test --doc");
    }
  }
  const passed = outcomes.reduce((total, outcome) => total + passedCount(outcome.output), 0);
  log += `\n${outcomes.length.toString()} test programs, ${passed.toString()} tests passed, ${docPassed.toString()} doc tests passed\n`;
  if (skipped.length > 0) {
    log += `\n${skipped.length.toString()} heavy test programs skipped (fullcheck runs them):\n`;
    for (const binary of skipped) {
      log += `    ${rerunCommand(binary)}\n`;
    }
  }
  if (failed.length > 0) {
    log += `error: ${failed.length.toString()} targets failed:\n`;
    for (const target of failed) {
      log += `    ${target}\n`;
    }
  }
  const times = outcomes.map((outcome) => ({
    command: rerunCommand(outcome.binary),
    seconds: outcome.seconds,
  }));
  return {
    code: failed.length > 0 ? 1 : 0,
    log: Buffer.from(log),
    times,
    skipped: skipped.length,
    flaky,
  };
}

/**
 * 流さない重いテストプログラムと、流すものを分ける。`heavy` が名指すパッケージの重いテストは流し、名指さないものは流さない。
 * 一覧に無いテストは、`selected` が名指すパッケージのものだけを流す（`selected` が `null` ならすべて）。
 * 飛ばしたものは、実行の順（パッケージ、ターゲット）に並べる。
 */
export function splitHeavy(
  binaries: readonly TestBinary[],
  selected: ReadonlySet<string> | null,
  heavy: Heavy,
): readonly [readonly TestBinary[], TestBinary[]] {
  const skipped: TestBinary[] = [];
  const running: TestBinary[] = [];
  for (const binary of binaries) {
    if (isHeavy(binary)) {
      if (includesHeavy(heavy, binary.package)) {
        running.push(binary);
      } else {
        skipped.push(binary);
      }
    } else if (selected === null || selected.has(binary.package)) {
      running.push(binary);
    }
  }
  return [skipped.toSorted(comparePrograms), running];
}

/** `cargo test` にパッケージを選ぶ引数。 */
export function packageArgs(packages: readonly string[] | null): readonly string[] {
  if (packages === null) {
    return ["--workspace"];
  }
  return packages.flatMap((packageName) => ["-p", packageName]);
}

/** `cargo test` で名指したテストプログラムを選ぶ引数。パッケージとターゲットはそれぞれ1回だけ並べる。 */
export function programArgs(programs: readonly Program[]): readonly string[] {
  const packageNames = [...new Set(programs.map((program) => program.package))].toSorted(
    compareCodePoints,
  );
  const targets = [...new Set(programs.map((program) => program.target))].toSorted(
    compareCodePoints,
  );
  const args: string[] = [];
  for (const packageName of packageNames) {
    args.push("-p", packageName);
  }
  for (const target of targets) {
    args.push("--test", target);
  }
  return args;
}

/** 同時に流せるものを `jobs` 個ずつ流し、残りを順に流す。 */
export async function runBinaries(
  binaries: readonly TestBinary[],
  linked: readonly string[],
  jobs: number,
): Promise<Outcome[]> {
  // 走った後に消さない。同じチェックアウトで同時に走る検査の一時ファイルを消さないため。
  const unstarted: Outcome[] = [];
  const ready: TestBinary[] = [];
  for (const binary of binaries) {
    const temp = tempRoot(binary);
    try {
      await mkdir(temp, { recursive: true });
      ready.push(binary);
    } catch (error) {
      unstarted.push({
        binary,
        passed: false,
        code: null,
        output: `cannot create the temporary directory ${temp}: ${describeError(error)}\n`,
        seconds: 0,
      });
    }
  }
  const serial = ready.filter(isSerial);
  const parallel = ready.filter((binary) => !isSerial(binary));
  const results: Outcome[] = [];
  let next = 0;
  const workerCount = Math.max(1, Math.min(jobs, parallel.length));
  const workers = Array.from({ length: workerCount }, async () => {
    for (;;) {
      const index = next;
      next += 1;
      const binary = parallel[index];
      if (binary === undefined) {
        return;
      }
      results.push(await runBinary(binary, linked));
    }
  });
  await Promise.all(workers);
  for (const binary of serial) {
    results.push(await runBinary(binary, linked));
  }
  results.push(...unstarted);
  return results;
}

/** テストプログラム1つを実行する。 */
async function runBinary(binary: TestBinary, linked: readonly string[]): Promise<Outcome> {
  return await runBinaryWithArgs(binary, linked, []);
}

/** テストプログラム1つを、追加の引数（回し直しの `--exact` とテストの名前）付きで実行する。 */
async function runBinaryWithArgs(
  binary: TestBinary,
  linked: readonly string[],
  args: readonly string[],
): Promise<Outcome> {
  const parts = testCommandParts(binary, linked);
  const started = performance.now();
  try {
    const result = await runProcess(parts.program, [...parts.args, ...args], parts.cwd, {
      env: parts.env,
      replaceEnv: true,
    });
    return {
      binary,
      passed: result.code === 0,
      code: result.code,
      output: `${result.stdout.toString("utf8")}${result.stderr.toString("utf8")}`,
      seconds: (performance.now() - started) / 1000,
    };
  } catch (error) {
    return {
      binary,
      passed: false,
      code: null,
      output: `cannot run ${binary.executable}: ${describeError(error)}\n`,
      seconds: (performance.now() - started) / 1000,
    };
  }
}

/**
 * 落ちたテストプログラムを、libtest の `failures:` の一覧の名前だけを `--exact` で選んで1回だけ回し直す。
 * 回し直しの出力がその名前の数だけ通ったことを示すときだけ揺れとして返し、そのプログラムは通ったものにする。
 */
async function rerunFailed(outcomes: Outcome[], linked: readonly string[]): Promise<Flaky[]> {
  const flaky: Flaky[] = [];
  for (const outcome of outcomes) {
    if (outcome.passed) {
      continue;
    }
    const tests = testsToRerun(outcome.output, outcome.code);
    if (tests.length === 0) {
      continue;
    }
    const rerun = await runBinaryWithArgs(outcome.binary, linked, ["--exact", ...tests]);
    const entry = applyRerun(outcome, tests, rerun);
    if (entry !== undefined) {
      flaky.push(entry);
    }
  }
  return flaky;
}
