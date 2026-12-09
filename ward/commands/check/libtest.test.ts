// libtest の出力の読みと、集計・揺れの記録・時間の長いテストプログラムの一覧。記録した libtest の出力を見本にして確かめる（`ward/fixtures/check/`）。
import { deepStrictEqual, ok, strictEqual } from "node:assert";
import { test } from "node:test";

import {
  type Flaky,
  type ProgramTime,
  applyRerun,
  failedTestNames,
  finishLog,
  flakyRecords,
  passedCount,
  rerunPassed,
  slowestLines,
  summaryCounts,
  testsToRerun,
} from "./libtest.ts";
import { ALWAYS_FAILS, FLAKY_FIRST, FLAKY_RERUN, names, outcome, programTime } from "./testing.ts";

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
