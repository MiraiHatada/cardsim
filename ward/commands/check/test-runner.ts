// テストプログラムを同時に流す。`cargo test` はテストプログラムを1つずつ順に実行するので、数が増えるほど待ち時間が伸びる。
// ビルドは Cargo に任せ、できた実行ファイルを同時に実行する。
//
// 落ちたプログラムは、libtest の `failures:` の一覧の名前だけを `--exact` で選んで1回だけ回し直す。
// 一覧の名前の数が最後の集計の `<m> failed` と一致しない（途中で切れた）ときと、終了コードが libtest のテストの失敗（101）でない（異常終了）ときは回し直さない。
// 回し直しでその名前の数だけ通ったときだけ揺れとし、`out/check-all/flaky.jsonl` に残す。
import { appendFile, mkdir } from "node:fs/promises";
import { basename, delimiter, dirname, isAbsolute, join, relative, sep } from "node:path";

import { arrayField, field, stringField, stringsOf } from "../../lib/cargo-metadata.ts";
import { describeError, isRecord } from "../../lib/json.ts";
import { compareCodePoints } from "../../lib/order.ts";
import { runProcess } from "../../lib/process.ts";
import { nowUtc } from "../../lib/time.ts";
import { Graph, type Program, comparePrograms } from "./changed.ts";
import { formatSecondsPlain } from "./table.ts";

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
  ["cardsim-gui", "replay"],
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

/** 時間の長いテストプログラムを出す件数。 */
const SLOWEST = 5;

/** libtest がテストの失敗で終わるときの終了コード。 */
const LIBTEST_FAILED = 101;

/** テストプログラム1つにかかった時間。`command` は回し直しのコマンド。 */
export interface ProgramTime {
  readonly command: string;
  readonly seconds: number;
}

/** テストプログラムの種類。回し直しのコマンドの選び方が変わる。 */
export type TargetKind = "lib" | "bin" | "example" | "integration";

/** ビルドしたテストプログラム。 */
export interface TestBinary {
  readonly package: string;
  readonly target: string;
  readonly kind: TargetKind;
  readonly executable: string;
  readonly manifest: string;
  /** Cargo がこのプログラムに渡す欄のうち、パッケージとビルドスクリプトから決まるもの。 */
  readonly env: readonly (readonly [string, string])[];
}

/** テストプログラムの結果。 */
export interface Outcome {
  readonly binary: TestBinary;
  passed: boolean;
  /** プロセスの終了コード。起動できなかったなら `null`。 */
  readonly code: number | null;
  output: string;
  readonly seconds: number;
}

/** 揺れとして扱ったテスト。最初は落ち、回し直しで通った。 */
export interface Flaky {
  /** パッケージの名前。 */
  readonly package: string;
  /** テストプログラムの名前。 */
  readonly program: string;
  /** 回し直しのコマンド（落ちたテストだけを `--exact` で選ぶ）。 */
  readonly command: string;
  /** 回し直しで通ったテストの名前。 */
  readonly tests: readonly string[];
}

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

/** 回し直すコマンドの引数。ターゲットの種類ごとに選び方が変わる。 */
function rerunArgs(binary: TestBinary): string {
  let selector: string;
  if (binary.kind === "lib") {
    selector = "--lib";
  } else if (binary.kind === "bin") {
    selector = `--bin ${binary.target}`;
  } else if (binary.kind === "example") {
    selector = `--example ${binary.target}`;
  } else {
    selector = `--test ${binary.target}`;
  }
  return `-p ${binary.package} ${selector}`;
}

/** リポジトリのルートからそのまま打てる回し直しのコマンド。 */
export function rerunCommand(binary: TestBinary): string {
  return `cargo test ${rerunArgs(binary)}`;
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
    let result;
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

/** 揺れの一覧と、時間の長いテストプログラムの一覧をログの最後に足す。 */
export function finishLog(
  text: string,
  flaky: readonly Flaky[],
  times: readonly ProgramTime[],
): string {
  let log = text;
  const flakyCount = flaky.reduce((total, entry) => total + entry.tests.length, 0);
  if (flakyCount > 0) {
    if (log !== "") {
      if (!log.endsWith("\n")) {
        log += "\n";
      }
      log += "\n";
    }
    log += `flaky: ${flakyCount.toString()} tests passed on the rerun\n`;
    for (const entry of flaky) {
      log += `    ${entry.package} ${entry.program}: ${entry.tests.join(", ")}\n`;
      log += `    rerun: ${entry.command}\n`;
    }
  }
  const slowest = slowestLines(times, SLOWEST);
  if (slowest.length > 0) {
    log += `\n${slowest.join("\n")}\n`;
  }
  return log;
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
  let build;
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
  let result;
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

/** ライブラリのターゲットの種類。どれも `cargo test --lib` で選べる。 */
const LIBRARY_KINDS: readonly string[] = [
  "lib",
  "rlib",
  "dylib",
  "cdylib",
  "staticlib",
  "proc-macro",
];

/** ターゲットの種類の並びから、テストプログラムの種類を決める。知らない種類は、打てるコマンドが無いのでエラーにする。 */
export function targetKind(kinds: readonly string[]): TargetKind {
  if (kinds.includes("test")) {
    return "integration";
  }
  if (LIBRARY_KINDS.some((kind) => kinds.includes(kind))) {
    return "lib";
  }
  if (kinds.includes("bin")) {
    return "bin";
  }
  if (kinds.includes("example")) {
    return "example";
  }
  throw new Error(
    `a test program of an unknown target kind: [${kinds.map((kind) => JSON.stringify(kind)).join(", ")}]`,
  );
}

/** JSONの1行を読む。オブジェクトでなければ `undefined`。 */
function parseMessage(line: string): Record<string, unknown> | undefined {
  let value: unknown;
  try {
    value = JSON.parse(line);
  } catch {
    return undefined;
  }
  return isRecord(value) ? value : undefined;
}

/** `--message-format=json` の出力から、テストプログラムを取り出す。知らないパッケージのものは黙って飛ばさない。 */
export function parseBinaries(messages: string, graph: Graph): TestBinary[] {
  const scriptEnv = buildScriptEnv(messages);
  const programs = builtPrograms(messages);
  const binaries: TestBinary[] = [];
  for (const line of messages.split("\n")) {
    const message = parseMessage(line);
    if (message === undefined) {
      continue;
    }
    if (field(message, "reason") !== "compiler-artifact") {
      continue;
    }
    if (field(field(message, "profile"), "test") !== true) {
      continue;
    }
    const executable = stringField(message, "executable");
    const manifest = stringField(message, "manifest_path");
    if (executable === null || manifest === null) {
      continue;
    }
    const packageName = graph.packageOfManifest(manifest);
    if (packageName === undefined) {
      throw new Error(`a test program of an unknown package: ${manifest}`);
    }
    const kinds = stringsOf(field(field(message, "target"), "kind"));
    const kind = targetKind(kinds);
    const env: (readonly [string, string])[] = [...graph.envOf(packageName)];
    const packageId = stringField(message, "package_id");
    if (kind === "integration" && packageId !== null) {
      env.push(...(programs.get(packageId) ?? []));
    }
    if (packageId !== null) {
      env.push(...(scriptEnv.get(packageId) ?? []));
    }
    binaries.push({
      package: packageName,
      target: stringField(field(message, "target"), "name") ?? "",
      kind,
      executable,
      manifest,
      env,
    });
  }
  return binaries;
}

/** パッケージID → ビルドスクリプトが決めた欄（`OUT_DIR` と `cargo:rustc-env`）。Cargo は実行時にも渡す。 */
export function buildScriptEnv(
  messages: string,
): ReadonlyMap<string, readonly (readonly [string, string])[]> {
  const scripts = new Map<string, (readonly [string, string])[]>();
  for (const line of messages.split("\n")) {
    const message = parseMessage(line);
    if (message === undefined || field(message, "reason") !== "build-script-executed") {
      continue;
    }
    const packageId = stringField(message, "package_id");
    if (packageId === null) {
      continue;
    }
    const env: (readonly [string, string])[] = [];
    const outDir = stringField(message, "out_dir");
    if (outDir !== null) {
      env.push(["OUT_DIR", outDir]);
    }
    for (const pair of arrayField(message, "env") ?? []) {
      if (Array.isArray(pair)) {
        const name: unknown = pair[0];
        const value: unknown = pair[1];
        if (typeof name === "string" && typeof value === "string") {
          env.push([name, value]);
        }
      }
    }
    scripts.set(packageId, env);
  }
  return scripts;
}

/** パッケージのID → `CARGO_BIN_EXE_<name>` の欄。Cargo は結合テストに実行時にも渡す。 */
export function builtPrograms(
  messages: string,
): ReadonlyMap<string, readonly (readonly [string, string])[]> {
  const programs = new Map<string, (readonly [string, string])[]>();
  for (const line of messages.split("\n")) {
    const message = parseMessage(line);
    if (message === undefined || field(message, "reason") !== "compiler-artifact") {
      continue;
    }
    if (field(field(message, "profile"), "test") === true) {
      continue;
    }
    if (!stringsOf(field(field(message, "target"), "kind")).includes("bin")) {
      continue;
    }
    const packageId = stringField(message, "package_id");
    const name = stringField(field(message, "target"), "name");
    const executable = stringField(message, "executable");
    if (packageId === null || name === null || executable === null) {
      continue;
    }
    const entries = programs.get(packageId) ?? [];
    entries.push([`CARGO_BIN_EXE_${name}`, executable]);
    programs.set(packageId, entries);
  }
  return programs;
}

/** ビルドスクリプトが指定したリンク先。ターゲットの中のものを、Cargo と同じく実行時のDLLの探索に足す。 */
export function linkedDirs(messages: string): readonly string[] {
  const dirs = new Set<string>();
  for (const line of messages.split("\n")) {
    const message = parseMessage(line);
    if (message === undefined || field(message, "reason") !== "build-script-executed") {
      continue;
    }
    for (const pathValue of arrayField(message, "linked_paths") ?? []) {
      if (typeof pathValue !== "string") {
        continue;
      }
      // `native=<dir>` の形でも `<dir>` の形でも来る。
      const equals = pathValue.indexOf("=");
      dirs.add(equals < 0 ? pathValue : pathValue.slice(equals + 1));
    }
  }
  return [...dirs].toSorted(compareCodePoints);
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

/** 実行ファイルの `<target>/<profile>`。 */
export function profileDir(executable: string): string {
  const directory = dirname(executable);
  if (basename(directory) === "deps") {
    return dirname(directory);
  }
  // テストの実行ファイルを `build` の下に置く Cargo の形。
  if (basename(directory) === "out") {
    const build = ancestor(directory, 3);
    if (build !== undefined && basename(build) === "build") {
      return ancestor(directory, 4) ?? directory;
    }
  }
  return dirname(directory);
}

/** 実行ファイルのワークスペースの `<target>`。`CARGO_TARGET_DIR` を変えても実行ファイルのパスから追える。 */
export function targetDir(executable: string): string {
  const profile = profileDir(executable);
  return dirname(profile);
}

/** `path` の `count` 個上のディレクトリ。無ければ `undefined`。 */
function ancestor(path: string, count: number): string | undefined {
  let current: string | undefined = path;
  for (let index = 0; index < count; index += 1) {
    if (current === undefined) {
      return undefined;
    }
    const parent = dirname(current);
    current = parent === current ? undefined : parent;
  }
  return current;
}

/** 一時ファイルを `<target>/t` に置く。Defender による一時ファイルの走査を減らすため。 */
export function tempRoot(binary: TestBinary): string {
  return join(targetDir(binary.executable), "t");
}

/** 子のプロセスに渡すコマンドの組み立て。 */
export interface CommandParts {
  readonly program: string;
  readonly args: readonly string[];
  readonly cwd: string;
  readonly env: Record<string, string>;
}

/**
 * テストプログラム1つを、Cargo と同じ作業ディレクトリと環境で動かすコマンド。
 * 自分も Cargo から起こされることがあるので、受け継いだ `CARGO_PKG_*` を消してから書き込む。
 */
export function testCommandParts(binary: TestBinary, linked: readonly string[]): CommandParts {
  const manifestDir = dirname(binary.manifest);
  const temp = tempRoot(binary);
  const env: Record<string, string> = {};
  for (const [name, value] of Object.entries(process.env)) {
    if (value === undefined || name.startsWith("CARGO_PKG_")) {
      continue;
    }
    env[name] = value;
  }
  env["CARGO_MANIFEST_DIR"] = manifestDir;
  env["CARGO_MANIFEST_PATH"] = binary.manifest;
  for (const [name, value] of binary.env) {
    env[name] = value;
  }
  env["TEMP"] = temp;
  env["TMP"] = temp;
  // 一時のフォルダーから親のチェックアウトの `.git` を見つけないようにする。
  env["GIT_CEILING_DIRECTORIES"] = temp;

  // 実行ファイルは `<target>/<profile>/deps` か `.../build/<パッケージ>/<hash>/out` にある。
  const out = dirname(binary.executable);
  const profile = profileDir(binary.executable);
  const target = targetDir(binary.executable);
  const path: string[] = linked.filter((directory) => isInside(directory, target));
  path.push(profile, out);
  const existing = process.env["PATH"];
  if (existing !== undefined) {
    path.push(...existing.split(delimiter));
  }
  // Windows の環境変数の名前は大文字・小文字を区別しないので、写した `Path` を消してから書き込む。
  for (const name of Object.keys(env)) {
    if (name.toLowerCase() === "path") {
      delete env[name];
    }
  }
  env["PATH"] = path.join(delimiter);
  return { program: binary.executable, args: [], cwd: manifestDir, env };
}

/** `child` が `parent` の中か（同じパスも含む）。 */
function isInside(child: string, parent: string): boolean {
  const path = relative(parent, child);
  return path !== "" && !path.startsWith("..") && !isAbsolute(path) && !path.startsWith(`..${sep}`);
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

/**
 * 回し直しの結果を最初の結果の出力に書き足す。回し直しが選んだ名前 `tests` の数だけ通ったときだけ、そのプログラムを通ったものにして揺れを返す。
 */
export function applyRerun(
  outcome: Outcome,
  tests: readonly string[],
  rerun: Outcome,
): Flaky | undefined {
  const command = `${rerunCommand(outcome.binary)} -- --exact ${tests.join(" ")}`;
  const passed = rerun.passed && rerunPassed(rerun.output, tests.length);
  const result = passed ? "passed" : "failed";
  const label = `${outcome.binary.target} (${outcome.binary.package}) with --exact`;
  outcome.output += `\n     Rerun of ${label} ${result}\n${rerun.output}`;
  if (!passed) {
    return undefined;
  }
  outcome.passed = true;
  return {
    package: outcome.binary.package,
    program: outcome.binary.target,
    command,
    tests,
  };
}

/**
 * 回し直すテストの名前。
 * 終了コードが libtest のテストの失敗（101）のプログラムについて、最後の集計の行が `FAILED. <n> passed; <m> failed; …` で、`failures:` の一覧から読んだ名前の数が `<m>` と一致するときだけ返す。
 * 異常終了した・集計が無い・読めない・数が合わないときは空（読めなかった失敗を揺れとして通さない）。
 */
export function testsToRerun(output: string, code: number | null): readonly string[] {
  if (code !== LIBTEST_FAILED) {
    return [];
  }
  const names = failedTestNames(output);
  if (names.length === 0 || failedCount(output) !== names.length) {
    return [];
  }
  return names;
}

/** libtest の最後の `test result: FAILED. …` の行から、`<m> failed` の `<m>` を読む。 */
function failedCount(output: string): number | undefined {
  const counts = summaryCounts(output, "FAILED");
  return counts === undefined ? undefined : counts.failed;
}

/**
 * 回し直しの出力が、選んだテストだけを全部通したことを表すか。
 * 最後の集計が `test result: ok. <k> passed; 0 failed; …` で、`<k>` が回し直した名前の数と一致するときだけ。
 * 0件の実行や数が合わない集計では通ったとしない。
 */
export function rerunPassed(output: string, tests: number): boolean {
  const counts = summaryCounts(output, "ok");
  return counts !== undefined && counts.passed === tests && counts.failed === 0;
}

/** libtest の最後の `test result: <verdict>. …` の行から、`(passed, failed)` を読む。 */
export function summaryCounts(
  output: string,
  verdict: string,
): { readonly passed: number; readonly failed: number } | undefined {
  const prefix = `test result: ${verdict}. `;
  const lines = output.split("\n");
  for (let index = lines.length - 1; index >= 0; index -= 1) {
    const line = (lines[index] ?? "").replace(/\r+$/u, "");
    if (!line.startsWith(prefix)) {
      continue;
    }
    const tokens = line
      .slice(prefix.length)
      .split(/\s+/u)
      .filter((token) => token !== "");
    const count = (label: string): number | undefined => {
      for (let position = 0; position + 1 < tokens.length; position += 1) {
        const word = (tokens[position + 1] ?? "").replace(/;+$/u, "");
        if (word === label) {
          const text = tokens[position] ?? "";
          if (/^[0-9]+$/u.test(text)) {
            return Number(text);
          }
          return undefined;
        }
      }
      return undefined;
    };
    const passed = count("passed");
    const failed = count("failed");
    return passed === undefined || failed === undefined ? undefined : { passed, failed };
  }
  return undefined;
}

/** libtest が最後に出す `failures:` の一覧から、落ちたテストの名前を読む。一覧が無ければ空。 */
export function failedTestNames(output: string): readonly string[] {
  let names: string[] = [];
  let inList = false;
  let started = false;
  for (const raw of output.split("\n")) {
    const line = raw.replace(/\r+$/u, "");
    if (line.trim() === "failures:") {
      names = [];
      inList = true;
      started = false;
      continue;
    }
    if (!inList) {
      continue;
    }
    if (line.trim() === "") {
      // 一覧の前の空行は飛ばし、名前が始まった後の空行で終える。
      if (started) {
        inList = false;
      }
      continue;
    }
    if (line.startsWith("    ")) {
      started = true;
      names.push(line.slice(4).trimEnd());
    } else {
      inList = false;
    }
  }
  return names;
}

/** 揺れを `out/check-all/flaky.jsonl` に1行ずつ足す。時刻はUTC、`commit` はHEAD。 */
async function appendFlakyRecords(root: string, flaky: readonly Flaky[]): Promise<void> {
  const path = join(root, "out", "check-all", "flaky.jsonl");
  await mkdir(dirname(path), { recursive: true });
  const records = flakyRecords(nowUtc(), await headCommit(root), flaky);
  await appendFile(path, records.map((record) => `${record}\n`).join(""));
}

/** 揺れたテスト1つにつき1行のJSON。 */
export function flakyRecords(
  time: string,
  commit: string,
  flaky: readonly Flaky[],
): readonly string[] {
  const records: string[] = [];
  for (const entry of flaky) {
    for (const test of entry.tests) {
      records.push(
        JSON.stringify({
          time,
          commit,
          package: entry.package,
          program: entry.program,
          test,
          command: entry.command,
        }),
      );
    }
  }
  return records;
}

/** `HEAD` のコミット。`git` を回せない（リポジトリでない）なら空。 */
async function headCommit(root: string): Promise<string> {
  try {
    const result = await runProcess("git", ["-C", root, "rev-parse", "HEAD"], root);
    return result.code === 0 ? result.stdout.toString("utf8").trim() : "";
  } catch {
    return "";
  }
}

/** 時間の長いテストプログラムの上位を、見出しと1行ずつの並びにする。時間の降順、同じならコマンドの順。 */
export function slowestLines(times: readonly ProgramTime[], limit: number): readonly string[] {
  if (times.length === 0 || limit === 0) {
    return [];
  }
  const sorted = [...times].toSorted((a, b) => {
    const bySeconds = b.seconds - a.seconds;
    return bySeconds !== 0 ? bySeconds : compareCodePoints(a.command, b.command);
  });
  const shown = Math.min(sorted.length, limit);
  const lines = [`the ${shown.toString()} slowest test programs of ${sorted.length.toString()}:`];
  for (const time of sorted.slice(0, shown)) {
    lines.push(`${formatSecondsPlain(time.seconds).padStart(7)}s  ${time.command}`);
  }
  return lines;
}

/** `test result: ok. N passed; ...` のNを足す。 */
export function passedCount(output: string): number {
  let total = 0;
  for (const line of output.split("\n")) {
    if (!line.startsWith("test result: ")) {
      continue;
    }
    const words = line.slice("test result: ".length).split(/\s+/u);
    const text = words[1] ?? "";
    if (/^[0-9]+$/u.test(text)) {
      total += Number(text);
    }
  }
  return total;
}
