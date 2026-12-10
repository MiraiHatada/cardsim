// libtest の出力を読み、通った数・落ちたテストの名前・回し直しの結果と、揺れの記録・時間の長いテストプログラムの一覧を作る。
import { appendFile, mkdir } from "node:fs/promises";
import { dirname, join } from "node:path";

import { compareCodePoints } from "../../lib/order.ts";
import { runProcess } from "../../lib/process.ts";
import { linesOf } from "../../lib/text.ts";
import { nowUtc } from "../../lib/time.ts";
import { type TestBinary, rerunCommand } from "./cargo-messages.ts";
import { formatSecondsPlain } from "./table.ts";

/** テストプログラム1つにかかった時間。`command` は回し直しのコマンド。 */
export interface ProgramTime {
  readonly command: string;
  readonly seconds: number;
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

/** libtest がテストの失敗で終わるときの終了コード。 */
const LIBTEST_FAILED = 101;

/** 時間の長いテストプログラムを出す件数。 */
const SLOWEST = 5;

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
  const lines = linesOf(output);
  for (let index = lines.length - 1; index >= 0; index -= 1) {
    const line = lines[index] ?? "";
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
  for (const line of linesOf(output)) {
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

/** libtest の落ちたテストの区画（最初の `failures:` から、その後の `test result:` の行まで）の範囲。プログラムごとに1つ。 */
export function failureSections(
  lines: readonly string[],
): readonly { readonly start: number; readonly end: number }[] {
  const sections: { start: number; end: number }[] = [];
  let start: number | undefined;
  for (const [index, line] of lines.entries()) {
    if (start === undefined) {
      if (line === "failures:") {
        start = index;
      }
    } else if (line.startsWith("test result: ")) {
      sections.push({ start, end: index + 1 });
      start = undefined;
    }
  }
  return sections;
}

/** 最後の `error: N targets failed:` の一覧の範囲。無ければ `undefined`。 */
export function failedListRange(
  lines: readonly string[],
): { readonly start: number; readonly end: number } | undefined {
  let index = -1;
  for (let position = lines.length - 1; position >= 0; position -= 1) {
    const line = lines[position] ?? "";
    if (line.startsWith("error: ") && line.endsWith(" targets failed:")) {
      const count = line.slice("error: ".length, line.length - " targets failed:".length);
      if (/^[0-9]+$/u.test(count)) {
        index = position;
        break;
      }
    }
  }
  if (index < 0) {
    return undefined;
  }
  const line = lines[index] ?? "";
  const count = Number(line.slice("error: ".length, line.length - " targets failed:".length));
  return { start: index, end: Math.min(index + 1 + count, lines.length) };
}

/** 遅いテストの一覧の見出しの行。無ければ `undefined`。 */
export function slowestListStart(lines: readonly string[]): number | undefined {
  for (let position = lines.length - 1; position >= 0; position -= 1) {
    const line = lines[position] ?? "";
    if (
      line.startsWith("the ") &&
      line.includes(" slowest test programs of ") &&
      line.endsWith(":")
    ) {
      return position;
    }
  }
  return undefined;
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

/** 揺れを `out/check-all/flaky.jsonl` に1行ずつ足す。時刻はUTC、`commit` はHEAD。 */
export async function appendFlakyRecords(root: string, flaky: readonly Flaky[]): Promise<void> {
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
